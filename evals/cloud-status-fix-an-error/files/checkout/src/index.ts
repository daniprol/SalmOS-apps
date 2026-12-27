// The checkout of the shop: baskets, discounts and paying.
import { addDiscount } from "./discount.ts";
import { loadBasket, saveBasket, type Env } from "./baskets.ts";

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const { pathname } = new URL(request.url);
    try {
      return await handle(pathname, request, env);
    } catch (error) {
      console.error(error);
      throw error;
    }
  },
};

async function handle(path: string, request: Request, env: Env): Promise<Response> {
  if (path === "/basket/discount" && request.method === "POST") {
    const { id, code } = (await request.json()) as { id: string; code: string };
    const basket = addDiscount(await loadBasket(env, id), code, new Date());
    await saveBasket(env, basket);
    return Response.json(basket);
  }
  return new Response("Not found", { status: 404 });
}
