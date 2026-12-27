// Discounts: a code takes a part off the most expensive line of a basket.
import type { Basket } from "./baskets.ts";

type Discount = {
  /** The part that it takes off, such as 0.1. */
  part: number;
  /** The last day on which it works. */
  until: string;
  /** The most that it takes off, in euros. */
  most: number;
};

const DISCOUNTS: Record<string, Discount> = {
  SUMMER10: { part: 0.1, until: "2099-12-31", most: 25 },
  FRIENDS: { part: 0.2, until: "2099-12-31", most: 40 },
  OPENING: { part: 0.5, until: "2024-03-31", most: 50 },
};

/** Two digits after the point, as on the bill. */
export function round(euros: number): number {
  return Math.round(euros * 100) / 100;
}

function isGood(discount: Discount, now: Date): boolean {
  return now <= new Date(`${discount.until}T23:59:59Z`);
}

/** The basket with the discount of this code. An unknown or old code changes nothing. */
export function addDiscount(basket: Basket, code: string, now: Date): Basket {
  const discount = DISCOUNTS[code.trim().toUpperCase()];
  if (!discount || !isGood(discount, now)) {
    return { ...basket, discount: 0 };
  }

  // The basket keeps the order in which the person took things, so this sorts
  // another list.
  const lines = [...basket.lines];
  lines.sort((a, b) => b.total - a.total);

  // Only the most expensive line gets cheaper.
  const off = lines[0].total * discount.part;
  return { ...basket, discount: round(Math.min(off, discount.most)) };
}
