import type { IndexedFile } from "../services/organizerService";

interface ResultListProps {
  items: IndexedFile[];
  itemHeight?: number;
  viewportHeight?: number;
  onOpen?: (item: IndexedFile) => void;
  onReveal?: (item: IndexedFile) => void;
}

const DEFAULT_ITEM_HEIGHT = 24;
const DEFAULT_VIEWPORT_HEIGHT = 160;

export function ResultList({
  items,
  itemHeight = DEFAULT_ITEM_HEIGHT,
  viewportHeight = DEFAULT_VIEWPORT_HEIGHT,
  onOpen,
  onReveal,
}: ResultListProps) {
  const visibleCount = Math.max(1, Math.floor(viewportHeight / itemHeight));
  const visibleItems = items.slice(0, visibleCount);
  return (
    <div
      data-testid="result-list"
      style={{ height: viewportHeight, overflow: "hidden" }}
    >
      {visibleItems.map((item) => (
        <div
          key={item.id}
          data-testid="result-item"
          title={item.path}
          style={{
            height: itemHeight,
            display: "flex",
            alignItems: "center",
            gap: 4,
          }}
        >
          <span
            data-testid="result-name"
            style={{
              flex: 1,
              minWidth: 0,
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
          >
            {item.name}
          </span>
          {onOpen ? (
            <button
              type="button"
              data-testid="result-open"
              onClick={() => onOpen(item)}
            >
              Open
            </button>
          ) : null}
          {onReveal ? (
            <button
              type="button"
              data-testid="result-reveal"
              onClick={() => onReveal(item)}
            >
              Reveal
            </button>
          ) : null}
        </div>
      ))}
    </div>
  );
}
