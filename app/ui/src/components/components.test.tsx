import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { DataTable, type Column } from "./DataTable";
import { Dialog, Drawer } from "./Dialog";
import { DiffView } from "./DiffView";
import { ErrorState } from "./Feedback";
import { Field, Input, Switch } from "./Field";
import { Gauge, gaugeTone, ProgressBar, Tape } from "./Meters";
import { StatusDot, StatusLabel, statusWord, type Status } from "./Status";

describe("Status", () => {
  it("gives every status its own word and glyph", () => {
    const all = Object.keys(statusWord) as Status[];
    const { container } = render(
      <>
        {all.map((s) => (
          <StatusLabel key={s} status={s} />
        ))}
      </>,
    );
    const spans = [...container.querySelectorAll("span.st")];
    expect(spans.map((s) => s.textContent)).toEqual(all.map((s) => statusWord[s]));
    for (const s of spans) expect(s.className).toMatch(/\bst-\w+/);
    expect(new Set(Object.values(statusWord)).size).toBe(all.length);
  });

  it("keeps the word in a dot for screen readers", () => {
    render(<StatusDot status="needs_human" />);
    expect(screen.getByText("needs human")).toHaveClass("st", "o", "st-human");
  });
});

describe("Meters", () => {
  it("tones the gauge at 70, 90 and 100 %", () => {
    expect([0, 69, 70, 89, 90, 100, 130].map((v) => gaugeTone(v))).toEqual([
      "acc",
      "acc",
      "blocked",
      "blocked",
      "failed",
      "failed",
      "failed",
    ]);
    expect([49, 50, 60].map((v) => gaugeTone(v, { warn_pct: 50, pause_pct: 60 }))).toEqual(["acc", "blocked", "failed"]);
  });

  it("reports values and clamps the drawn width", () => {
    const { container } = render(
      <>
        <Gauge value={130} label="Today" />
        <ProgressBar value={42.4} label="Tasks" />
      </>,
    );
    expect(screen.getByRole("meter", { name: "Today" })).toHaveAttribute("aria-valuenow", "130");
    expect(screen.getByRole("progressbar", { name: "Tasks" })).toHaveAttribute("aria-valuenow", "42");
    expect(container.querySelector(".gauge > i")).toHaveStyle({ width: "100%" });
  });

  it("draws one tick per tool call", () => {
    const { container } = render(<Tape ticks={["read", "edit", "error", "checkpoint", "now"]} label="5 tool calls" />);
    expect(screen.getByRole("img", { name: "5 tool calls" })).toBeInTheDocument();
    expect([...container.querySelectorAll(".tape > i")].map((i) => i.className)).toEqual(["", "e", "x", "k", "now"]);
  });
});

interface Row {
  name: string;
  tasks: number;
}

describe("DataTable", () => {
  const columns: Column<Row>[] = [
    { key: "name", header: "Project", cell: (r) => r.name },
    { key: "tasks", header: "Tasks", align: "right", cell: (r) => r.tasks, sort: (a, b) => a.tasks - b.tasks },
  ];
  const rows = [
    { name: "billing-api", tasks: 31 },
    { name: "web-app", tasks: 4 },
    { name: "mobile", tasks: 12 },
  ];

  it("sorts by a column and says so", async () => {
    render(<DataTable label="Projects" columns={columns} rows={rows} rowKey={(r) => r.name} />);
    const order = () => screen.getAllByRole("rowheader").map((c) => c.textContent);
    expect(order()).toEqual(["billing-api", "web-app", "mobile"]);

    await userEvent.click(screen.getByRole("button", { name: "Tasks" }));
    expect(order()).toEqual(["web-app", "mobile", "billing-api"]);
    expect(screen.getByRole("columnheader", { name: "Tasks" })).toHaveAttribute("aria-sort", "ascending");

    await userEvent.click(screen.getByRole("button", { name: "Tasks" }));
    expect(order()).toEqual(["billing-api", "mobile", "web-app"]);
    expect(screen.getByRole("columnheader", { name: "Tasks" })).toHaveAttribute("aria-sort", "descending");
  });
});

describe("DiffView", () => {
  it("marks added, removed and hunk lines and keeps the signs", () => {
    render(<DiffView lines={["@@ -1 +1 @@", "-old", "+new", " same"]} />);
    const region = screen.getByRole("region", { name: "Diff" });
    expect([...region.children].map((c) => c.className)).toEqual(["hu", "de", "ad", ""]);
    expect(within(region).getByText("+new")).toBeInTheDocument();
  });
});

describe("ErrorState", () => {
  it("shows the message, hides details behind a summary, and retries", async () => {
    const retry = vi.fn();
    render(
      <ErrorState
        title="Could not load projects"
        error={{ code: "store", message: "The database is locked.", details: "SQLITE_BUSY" }}
        onRetry={retry}
      />,
    );
    expect(screen.getByRole("alert")).toHaveTextContent("The database is locked.");
    expect(screen.getByText("Show details").tagName).toBe("SUMMARY");
    await userEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(retry).toHaveBeenCalledOnce();
  });
});

describe("Field and Switch", () => {
  it("ties the label, hint and error to the control", () => {
    render(
      <Field label="Name" hint="Shown in the sidebar" error="Name is required">
        {({ id, describedBy, invalid }) => <Input id={id} aria-describedby={describedBy} aria-invalid={invalid} />}
      </Field>,
    );
    const input = screen.getByLabelText("Name");
    expect(input).toHaveAccessibleDescription("Shown in the sidebar Name is required");
    expect(input).toHaveClass("err");
  });

  it("switches on and off and says which", async () => {
    function Demo() {
      const [on, setOn] = useState(false);
      return <Switch checked={on} onChange={setOn} label="Run tests" />;
    }
    render(<Demo />);
    const sw = screen.getByRole("button", { name: "Run tests" });
    expect(sw).toHaveTextContent("Off");
    await userEvent.click(sw);
    expect(sw).toHaveAttribute("aria-pressed", "true");
    expect(sw).toHaveTextContent("On");
  });
});

it("Esc right when a dialog opens over a drawer does not close the drawer", async () => {
  const onDrawer = vi.fn();
  const both = (inner: boolean) => (
    <Drawer open onOpenChange={onDrawer} title="Task">
      <Dialog open={inner} onOpenChange={() => {}} title="Go back" careful />
    </Drawer>
  );
  const { rerender } = render(both(false));
  // The keyboard is in the dialog a moment before the drawer stops to listen.
  const escape = (e: FocusEvent) => {
    if (e.target instanceof HTMLElement && e.target.classList.contains("dlg")) fireEvent.keyDown(e.target, { key: "Escape" });
  };
  document.addEventListener("focusin", escape);
  rerender(both(true));
  expect(await screen.findByRole("dialog", { name: "Go back" })).toHaveFocus();
  document.removeEventListener("focusin", escape);
  expect(onDrawer).not.toHaveBeenCalled();
});
