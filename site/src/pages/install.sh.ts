import type { APIRoute } from "astro";
import { installScript } from "../lib/installScript";
import { site } from "../lib/site";

/** The script knows the repository of the site. In a preview that one is invented, so it is left out. */
export const GET: APIRoute = () => new Response(installScript(site.isPreview ? null : site.repository));
