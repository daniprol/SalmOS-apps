//! The window: the tables with their columns at the left, and the question with its answer beside them.

use os_sdk::{Around, ButtonKind, IconName, TextAlign, TextStyle, UiNode, ui};

use crate::job::Job;
use crate::model::{COLUMN_STEP, Model, Side};
use crate::side;

/// How many columns show at a time: so many that each one can still be read.
const COLUMNS: usize = 8;
const COLUMNS_BESIDE: usize = COLUMN_STEP + 1;
/// The field for the question grows with it.
const LEAST_LINES: usize = 3;
const MOST_LINES: usize = 9;

pub fn window(model: &Model, _: &Around) -> UiNode {
    let mut window = if model.shows_files() {
        ui::sized_window("DataQuery", (680, 460), files(model))
    } else {
        let content = ui::split(0.24, fields(model), answer(model));
        ui::sized_window("DataQuery", (1120, 660), vec![content])
    };
    if let UiNode::Window { flush, .. } = &mut window {
        *flush = !model.shows_files();
    }
    window
}

/// Without a file, or to add one.
fn files(model: &Model) -> Vec<UiNode> {
    let mut content = Vec::new();
    if model.is_choosing {
        content.push(ui::row(vec![
            ui::icon_button("back", IconName::Back, "Back to the question"),
            ui::text("Add a file, to ask about several of them together"),
        ]));
    } else {
        content.push(ui::heading("Which data do you want to ask?"));
    }
    if !model.problem.is_empty() {
        content.push(UiNode::text(&model.problem, TextStyle::Error));
    }
    if model.files.is_empty() {
        content.push(ui::dim(
            "There are no data files yet. Every CSV, Parquet and SQLite file in the workspace shows here.",
        ));
        return content;
    }
    let mut list = ui::list("file", model.files.clone(), None);
    if let UiNode::List { icons, notes, .. } = &mut list {
        *icons = vec![IconName::Table; model.files.len()];
        let note = |path: &String| if model.paths.contains(path) { "open" } else { "" };
        *notes = model.files.iter().map(|path| note(path).into()).collect();
    }
    content.push(list);
    content
}

/// All tables with their columns. A click on a table shows its rows, and one on a column what is in it.
fn fields(model: &Model) -> UiNode {
    let (mut items, mut icons) = (Vec::new(), Vec::new());
    let (mut notes, mut depths) = (Vec::new(), Vec::new());
    let mut selected = None;
    for table in &model.tables {
        items.push(table.name.clone());
        icons.push(IconName::Table);
        notes.push(table.rows.map(|rows| grouped(rows as usize)).unwrap_or_default());
        depths.push(0);
        for column in &table.columns {
            if matches!(&model.side, Side::Column(it) if it.table == table.name && it.column == column.name)
            {
                selected = Some(items.len());
            }
            items.push(column.name.clone());
            icons.push(IconName::Tag);
            notes.push(column.kind.word().into());
            depths.push(1);
        }
    }
    let list = UiNode::List {
        id: "field".into(),
        items,
        icons,
        notes,
        depths,
        selected_index: selected,
        selected: None,
        drops: Vec::new(),
    };
    let buttons = ui::row(vec![
        ui::icon_button("close_files", IconName::Back, "Close these files and choose others"),
        UiNode::text("Tables", TextStyle::Strong),
        ui::icon_button("add_file", IconName::Plus, "Add a file"),
    ]);
    ui::column(vec![buttons, list])
}

fn answer(model: &Model) -> UiNode {
    let lines = model.sql.lines().count().clamp(LEAST_LINES, MOST_LINES);
    let question = UiNode::Input {
        id: "sql".into(),
        value: model.sql.clone(),
        placeholder: "A question in SQL, or ask your agent".into(),
        rows: lines as u16,
        plain: true,
        style: TextStyle::Normal,
        secret: false,
        select_all: false,
        keys: false,
        own: false,
    };
    let mut content = vec![ui::group("", vec![question]), buttons(model)];
    if !model.problem.is_empty() {
        content.push(UiNode::text(&model.problem, TextStyle::Error));
    }
    if !model.saved.is_empty() {
        content.push(ui::row(vec![
            ui::text(format!("Saved as {}", model.saved)),
            ui::button("open_saved", "Open in Sheets", ButtonKind::Normal),
        ]));
    }
    let rows = rows(model);
    content.push(match side::content(model) {
        Some(side) => ui::split(0.6, rows, side),
        None => rows,
    });
    ui::column(content)
}

fn buttons(model: &Model) -> UiNode {
    let page = &model.page;
    let is_busy = model.job.as_ref().is_some_and(|job| !matches!(job, Job::Count { .. }));
    let run = if is_busy {
        UiNode::button("stop", "Stop", ButtonKind::Normal)
    } else {
        ui::button("run", "Run", ButtonKind::Primary)
    };
    let mut chart = UiNode::icon_button("chart", IconName::Chart, "Chart", side::has_chart(page));
    if let UiNode::Button { active, .. } = &mut chart {
        *active = model.side == Side::Chart;
    }
    let mut buttons = vec![
        run,
        chart,
        UiNode::icon_button(
            "save",
            IconName::Save,
            "Save all rows as a CSV file",
            !page.rows.is_empty(),
        ),
        UiNode::Text { content: status(model), style: TextStyle::Dim, align: TextAlign::Right },
    ];
    if page.first > 0 || page.has_more {
        buttons.push(UiNode::icon_button(
            "previous",
            IconName::Back,
            "The rows before",
            page.first > 0,
        ));
        buttons.push(UiNode::icon_button(
            "next",
            IconName::Forward,
            "The next rows",
            page.has_more,
        ));
    }
    ui::row(buttons)
}

/// What goes on, or which rows these are.
fn status(model: &Model) -> String {
    match &model.job {
        Some(Job::Open { .. }) => return "Opening…".into(),
        Some(Job::Ask { .. }) => return "Looking for the answer…".into(),
        Some(Job::Column { column, .. }) => return format!("Going through {column}…"),
        Some(Job::Save { .. }) => return "Saving…".into(),
        Some(Job::Count { .. } | Job::Stop) | None => {}
    }
    let page = &model.page;
    let last = page.first + page.rows.len();
    match page.total {
        Some(1) => "1 row".into(),
        Some(total) if total == page.rows.len() => format!("{} rows", grouped(total)),
        Some(total) => {
            format!("{} to {} of {}", grouped(page.first + 1), grouped(last), grouped(total))
        }
        None if page.rows.is_empty() => String::new(),
        None => format!("{} to {}", grouped(page.first + 1), grouped(last)),
    }
}

fn rows(model: &Model) -> UiNode {
    let page = &model.page;
    let width = if model.side == Side::Nothing { COLUMNS } else { COLUMNS_BESIDE };
    let count = page.headers.len();
    let first = model.first_column.min(count.saturating_sub(1));
    let columns = first..count.min(first + width);
    let table = UiNode::Table {
        id: "row".into(),
        headers: page.headers.get(columns.clone()).unwrap_or_default().to_vec(),
        rows: page.rows.iter().map(|row| row[columns.clone()].to_vec()).collect(),
        icons: Vec::new(),
        selected_index: if let Side::Row(row) = model.side { Some(row) } else { None },
        selected: None,
        drops: Vec::new(),
    };
    if count <= width {
        return table;
    }
    let words = format!("Columns {} to {} of {count}", columns.start + 1, columns.end);
    ui::column(vec![
        ui::row(vec![
            ui::dim(words),
            UiNode::icon_button("columns_left", IconName::Back, "Columns before", first > 0),
            UiNode::icon_button(
                "columns_right",
                IconName::Forward,
                "More columns",
                columns.end < count,
            ),
        ]),
        table,
    ])
}

/// `1,234,567`
pub fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
