// Mock-only UI test; real adapter parity is covered by the service contract test.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ResultList } from "../src/components/ResultList";
import type { IndexedFile } from "../src/services/mock";

const items: IndexedFile[] = Array.from({ length: 10 }, (_, i) => ({
  id: i + 1,
  path: `dir/file${i + 1}.txt`,
  name: `file${i + 1}.txt`,
  kind: "file" as const,
}));

function countRenderedItems(html: string): number {
  return html.match(/data-testid="result-item"/g)?.length ?? 0;
}

describe("ResultList", () => {
  it("renders only the visible window by default", () => {
    const html = renderToStaticMarkup(<ResultList items={items} />);
    expect(countRenderedItems(html)).toBe(6);
  });

  it("honors custom itemHeight and viewportHeight", () => {
    const html = renderToStaticMarkup(
      <ResultList items={items} itemHeight={50} viewportHeight={100} />,
    );
    expect(countRenderedItems(html)).toBe(2);
  });

  it("renders every item when the window fits all items", () => {
    const html = renderToStaticMarkup(<ResultList items={items.slice(0, 3)} />);
    expect(countRenderedItems(html)).toBe(3);
  });

  it("renders fewer items at a mobile viewport height", () => {
    const html = renderToStaticMarkup(<ResultList items={items} viewportHeight={120} />);
    expect(countRenderedItems(html)).toBe(5);
  });
});
