import { test } from "node:test";
import { strict as assert } from "node:assert";
import { widgetDestination } from "../../src/widget/navigation.ts";

test("widget destinations accept valid epoch values and reject malformed payloads", () => {
  assert.equal(widgetDestination(1_700_000_000_000)?.getTime(), 1_700_000_000_000);
  for (const value of [null, "1700000000000", -1, Infinity, NaN, 4_102_444_800_001, 1.5])
    assert.equal(widgetDestination(value), null);
});
