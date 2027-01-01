import type { IndexedFile } from "../services/mock";

interface ResultListProps {
  items: IndexedFile[];
  itemHeight?: number;
  viewportHeight?: number;
}

const DEFAULT_ITEM_HEIGHT = 24;
const DEFAULT_VIEWPORT_HEIGHT = 160;

export function ResultList({
  items,
  itemHeight = DEFAULT_ITEM_HEIGHT,
  viewportHeight = DEFAULT_VIEWPORT_HEIGHT,
}: ResultListProps) {
  const visibleCount = Math.max(1, Math.floor(viewportHeight / itemHeight));
  const visibleItems = items.slice(0, visibleCount);
  return (
    <div data-testid="result-list" style={{ height: viewportHeight, overflow: "hidden" }}>
      {visibleItems.map((item) => (
        <div key={item.id} data-testid="result-item" style={{ height: itemHeight }}>
          {item.name}
        </div>
      ))}
    </div>
  );
}
