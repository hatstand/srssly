import { renderToString } from "react-dom/server";
import { expect, test } from "vitest";
import { App } from "./App";

test("renders", () => {
  expect(renderToString(<App />)).toContain("Srssly");
});
