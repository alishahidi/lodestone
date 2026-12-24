import { seo } from "../content/seo";
import type { Site } from "./site";

/** What search engines read about the page. It says only what the page shows too. */
export function structuredData({ address, github, licence, release }: Site): object {
  const website = `${address.href}#website`;
  const { appimage, deb, rpm } = release?.files ?? {};
  const download = appimage ?? deb ?? rpm;
  return {
    "@context": "https://schema.org",
    "@graph": [
      { "@type": "WebSite", "@id": website, name: "Lodestone", url: address.href, inLanguage: "en" },
      {
        "@type": "SoftwareApplication",
        name: "Lodestone",
        url: address.href,
        description: seo.description,
        image: new URL(seo.share.file, address).href,
        applicationCategory: "DeveloperApplication",
        operatingSystem: "Linux",
        isPartOf: { "@id": website },
        offers: { "@type": "Offer", price: 0, priceCurrency: "USD" },
        ...(github && { sameAs: github }),
        ...(licence && { license: licence }),
        ...(release && download && { softwareVersion: release.version, downloadUrl: download.url }),
      },
    ],
  };
}

/** JSON that can stand inside a script element: no text in it can end the element. */
export const asScript = (data: object): string => JSON.stringify(data).replaceAll("<", "\\u003c");
