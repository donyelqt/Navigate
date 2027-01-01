import { useEffect, useState } from "react";
import { Palette } from "./components/Palette";
import { createDefaultOrganizerService } from "./services/createService";

export function App() {
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [service] = useState(createDefaultOrganizerService);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((open) => !open);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  return (
    <>
      <h1>navigate</h1>
      <Palette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        service={service}
      />
    </>
  );
}
