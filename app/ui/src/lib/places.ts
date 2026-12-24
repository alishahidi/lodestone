const id = "[0-9A-Za-z-]+";
/** What a click outside the window can open. Everything else is refused, whoever asks for it. */
const places = [`/p/${id}`, `/p/${id}/plan`, `/p/${id}/board\\?task=${id}`, `/w/${id}/live`, `/w/${id}/changes/${id}`, "/workspaces", "/settings"];
const known = new RegExp(`^(?:${places.join("|")})$`);

/** Whether a path that came from outside the window is one of the places it may open. */
export const isPlace = (path: string) => known.test(path);
