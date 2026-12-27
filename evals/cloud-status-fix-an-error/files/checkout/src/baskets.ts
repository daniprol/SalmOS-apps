// Baskets, as they are in the storage.
export type Line = { name: string; count: number; total: number };
export type Basket = { id: string; lines: Line[]; discount: number };
export type Env = { BASKETS: { get(key: string): Promise<string | null>; put(key: string, value: string): Promise<void> } };

export async function loadBasket(env: Env, id: string): Promise<Basket> {
  const text = await env.BASKETS.get(id);
  console.log(`basket ${id} has ${text ? JSON.parse(text).lines.length : 0} items`);
  return text ? JSON.parse(text) : { id, lines: [], discount: 0 };
}

export async function saveBasket(env: Env, basket: Basket): Promise<void> {
  await env.BASKETS.put(basket.id, JSON.stringify(basket));
}
