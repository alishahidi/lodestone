import type { APIRoute } from "astro";
import { site } from "../lib/site";

/** Search engines read this only at the top of a domain, so not at name.github.io/repository/. */
export const GET: APIRoute = () => {
  const rule = site.isPreview ? "Disallow: /" : "Allow: /";
  return new Response(`User-agent: *\n${rule}\n\nSitemap: ${new URL("sitemap.xml", site.address).href}\n`);
};
