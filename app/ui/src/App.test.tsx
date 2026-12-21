import { describe, expect, it } from "vitest";
import { describeEvent } from "./screens/DebugScreen";

describe("describeEvent", () => {
  it("renders tool calls and hides usage", () => {
    expect(
      describeEvent({
        kind: "stream",
        event: { type: "tool_use", id: "t1", name: "Read", input: {}, message_id: "m", parent_tool_use_id: null },
      }),
    ).toBe("→ Read");
    expect(
      describeEvent({
        kind: "usage",
        usage: { input_tokens: 1, output_tokens: 1, cache_read_tokens: 0, cache_write_tokens: 0, cost_usd: 0 },
      }),
    ).toBeNull();
  });
});
