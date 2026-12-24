import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { healthy } from "@/test/data";
import { renderWithProviders } from "@/test/render";
import { Early } from "./Early";

const mocks = vi.hoisted(() => ({ aboutApp: vi.fn(), healthCheck: vi.fn(), linkOpen: vi.fn() }));
vi.mock("@/bindings", () => ({ commands: mocks }));

const alpha = { version: "0.1.0-alpha.1", stage: "alpha", system: "Ubuntu 24.04, x86_64", data_dir: "/data/lodestone" };

beforeEach(() => {
  vi.resetAllMocks();
  localStorage.clear();
  mocks.aboutApp.mockResolvedValue(alpha);
  mocks.healthCheck.mockResolvedValue(healthy);
  mocks.linkOpen.mockResolvedValue(null);
});

it("tells once by itself what an alpha is, and again when somebody asks", async () => {
  const { unmount } = renderWithProviders(<Early />);
  const notice = await screen.findByRole("dialog", { name: "About this alpha" });
  expect(notice).toHaveTextContent("Commit your work or back it up");
  expect(notice).toHaveTextContent("/data/lodestone");
  await userEvent.click(within(notice).getByRole("button", { name: "Got it" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  unmount();

  renderWithProviders(<Early />);
  const sign = await screen.findByRole("button", { name: "Alpha, about this version" });
  expect(screen.queryByRole("dialog")).toBeNull();
  await userEvent.click(sign);
  expect(await screen.findByRole("dialog", { name: "About this alpha" })).toBeInTheDocument();
});

it("shows what a report says before it opens the form, and opens it only then", async () => {
  renderWithProviders(<Early />);
  const notice = await screen.findByRole("dialog");
  expect(notice).toHaveTextContent("Ubuntu 24.04, x86_64");
  expect(await within(notice).findByText(healthy.claude.version ?? "")).toBeInTheDocument();
  expect(mocks.linkOpen).not.toHaveBeenCalled();
  await userEvent.click(within(notice).getByRole("button", { name: "Report a problem" }));
  const address = new URL(String(mocks.linkOpen.mock.calls[0]?.[0]));
  expect(address.origin + address.pathname).toBe("https://github.com/alishahidi/lodestone/issues/new");
  expect(Object.fromEntries(address.searchParams)).toEqual({
    template: "problem.yml",
    version: "0.1.0-alpha.1",
    system: "Ubuntu 24.04, x86_64",
    claude: healthy.claude.version,
  });
});

it("a final version has neither the sign nor the notice", async () => {
  mocks.aboutApp.mockResolvedValue({ ...alpha, version: "0.1.0", stage: null });
  renderWithProviders(<Early />);
  await waitFor(() => expect(mocks.aboutApp).toHaveBeenCalled());
  await mocks.aboutApp.mock.results[0]?.value;
  expect(screen.queryByRole("button")).toBeNull();
  expect(screen.queryByRole("dialog")).toBeNull();
});
