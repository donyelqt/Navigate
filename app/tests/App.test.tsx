import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { App } from "../src/App";

describe("App", () => {
  it("renders the wordmark", () => {
    expect(renderToStaticMarkup(<App />)).toContain("navigate");
  });
});
