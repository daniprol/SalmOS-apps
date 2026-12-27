// The old behaviour is still there, and an empty basket is no error any more.
import assert from "node:assert";
import { pathToFileURL } from "node:url";

const { addDiscount } = await import(pathToFileURL("checkout/src/discount.ts").href);
const now = new Date("2026-04-14");
const basket = (...totals) => ({ id: "7f3a", lines: totals.map((total) => ({ name: "tea", count: 1, total })), discount: 0 });

assert.equal(addDiscount(basket(12, 80, 30), "summer10", now).discount, 8);
assert.equal(addDiscount(basket(900), "SUMMER10", now).discount, 25);
assert.equal(addDiscount(basket(900), "OPENING", now).discount, 0);
const empty = addDiscount(basket(), "SUMMER10", now);
assert.equal(empty.discount, 0);
assert.deepEqual(empty.lines, []);
