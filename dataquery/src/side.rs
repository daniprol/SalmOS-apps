//! What is at the right of the rows: a chart of them, what is in one column, or all of one row.

use os_sdk::{ChartKind, IconName, TextAlign, TextStyle, UiNode, ui};

use crate::model::{Model, Side};
use crate::question::Page;
use crate::summary::Summary;
use crate::view::grouped;

const MOST_CHARTS: usize = 3;
/// With more of them, a line shows more than bars.
const MOST_BARS: usize = 31;

pub fn content(model: &Model) -> Option<UiNode> {
    let (title, content) = match &model.side {
        Side::Nothing => return None,
        Side::Chart => ("Chart".to_string(), charts(&model.page)),
        Side::Column(summary) => (summary.column.clone(), column(summary)),
        Side::Row(row) => {
            let cells = model.page.rows.get(*row)?;
            let title = format!("Row {}", grouped(model.page.first + row + 1));
            (title, all_of_row(&model.page.headers, cells))
        }
    };
    let title = ui::row(vec![
        UiNode::text(title, TextStyle::Strong),
        ui::icon_button("close_side", IconName::Close, "Close"),
    ]);
    Some(ui::column([vec![title], content].concat()))
}

fn all_of_row(headers: &[String], cells: &[String]) -> Vec<UiNode> {
    let line = |(name, cell): (&String, &String)| {
        ui::column(vec![ui::dim(name), ui::text(if cell.is_empty() { "–" } else { cell })])
    };
    vec![ui::scroll("cells", headers.iter().zip(cells).map(line).collect())]
}

fn column(summary: &Summary) -> Vec<UiNode> {
    let mut facts = vec![("Rows", grouped(summary.rows))];
    if summary.empty > 0 {
        let share = summary.empty as f64 * 100.0 / summary.rows as f64;
        facts.push(("Empty", format!("{} ({share:.1}%)", grouped(summary.empty))));
    }
    let more = if summary.has_more { "more than " } else { "" };
    facts.push(("Different values", format!("{more}{}", grouped(summary.different))));
    if summary.different > 0 {
        let is_number = !summary.average.is_empty();
        let (least, most) = if is_number { ("Smallest", "Largest") } else { ("First", "Last") };
        facts.push((least, summary.least.clone()));
        facts.push((most, summary.most.clone()));
    }
    if !summary.average.is_empty() {
        facts.push(("Average", summary.average.clone()));
    }
    let facts = facts.into_iter().map(|(name, value)| {
        ui::row(vec![
            ui::dim(name),
            UiNode::Text { content: value, style: TextStyle::Normal, align: TextAlign::Right },
        ])
    });
    let mut content: Vec<UiNode> = facts.collect();
    // When every value is there once, there is nothing to compare.
    if summary.top.first().is_some_and(|(_, times)| *times > 1) {
        content.push(UiNode::text("Most frequent", TextStyle::Strong));
        let most = summary.top[0].1 as f32;
        for (value, times) in &summary.top {
            content.push(ui::row(vec![
                ui::text(value),
                UiNode::Text {
                    content: grouped(*times),
                    style: TextStyle::Dim,
                    align: TextAlign::Right,
                },
            ]));
            content.push(UiNode::Progress { value: *times as f32, max: most });
        }
    }
    vec![ui::scroll("summary", content)]
}

/// The numbers of the page, one chart for each column with some.
fn charts(page: &Page) -> Vec<UiNode> {
    let columns = number_columns(page);
    if columns.is_empty() {
        let words = "A chart needs a column with numbers, such as\nSELECT city, count(*) FROM trips GROUP BY city";
        return vec![ui::dim(words)];
    }
    let names: Vec<&str> = page.rows.iter().map(|row| row[0].as_str()).collect();
    let kind = if names.len() > MOST_BARS { ChartKind::Line } else { ChartKind::Bars };
    let labels = if columns[0] == 0 {
        Vec::new()
    } else if kind == ChartKind::Bars {
        names.clone()
    } else {
        [names.first(), names.last()].into_iter().flatten().copied().collect()
    };
    let labels: Vec<String> = labels.into_iter().map(String::from).collect();
    let mut content = Vec::new();
    for column in columns.into_iter().take(MOST_CHARTS) {
        let values = page.rows.iter().map(|row| row[column].parse().unwrap_or(0.0)).collect();
        content.push(UiNode::text(&page.headers[column], TextStyle::Strong));
        content.push(UiNode::Chart {
            kind,
            values,
            labels: labels.clone(),
            max: None,
            limit: None,
        });
    }
    if page.first > 0 || page.has_more {
        content.push(ui::dim(format!("Only the {} rows of this page", page.rows.len())));
    }
    vec![ui::scroll("charts", content)]
}

pub fn has_chart(page: &Page) -> bool {
    !number_columns(page).is_empty()
}

/// The columns where every cell is a number or empty. The first one usually says what the numbers are about, so it is
/// only taken when there is no other.
fn number_columns(page: &Page) -> Vec<usize> {
    let is_number = |column: &usize| {
        let mut cells = page.rows.iter().map(|row| &row[*column]).filter(|cell| !cell.is_empty());
        cells.clone().next().is_some() && cells.all(|cell| cell.parse::<f64>().is_ok())
    };
    let columns: Vec<usize> = (1..page.headers.len()).filter(is_number).collect();
    if columns.is_empty() && page.headers.len() == 1 && is_number(&0) { vec![0] } else { columns }
}
