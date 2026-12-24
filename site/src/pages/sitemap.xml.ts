import type { APIRoute } from "astro";
import { site } from "../lib/site";

/** The site has one page. The one for wrong addresses does not belong here. */
export const GET: APIRoute = () => {
  const lines = [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">',
    `  <url><loc>${site.address.href}</loc></url>`,
    "</urlset>",
  ];
  return new Response(`${lines.join("\n")}\n`, { headers: { "content-type": "application/xml" } });
};
