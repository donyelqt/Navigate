import "./terminal.css";
import PaletteDemo from "./PaletteDemo";

export default function TerminalVariant() {
  return (
    <main className="variant-terminal">
      <div className="container top">
        <span>
          <span className="blink" aria-hidden="true" /> navigate
        </span>
        <nav>
          <a href="/">reference variant</a>
          <a href="/editorial">editorial variant</a>
        </nav>
      </div>

      <header className="container hero">
        <h1>
          every file, one <span className="bl">keystroke</span> away.
        </h1>
        <p className="sub">
          a local search engine for your whole machine. <b>no cloud</b>.{" "}
          <b>no ai</b>. <b>no accounts</b>. the binary links no http client,
          so the privacy policy is the dependency graph.
        </p>
        <PaletteDemo />
        <p className="palette-note">
          demo: twenty-four fixture files. the real app does this across your
          entire disk, ranked deterministically, from ctrl+k anywhere.
        </p>
      </header>

      <section className="container facts">
        <div className="fact">
          <b>ctrl+k, anywhere</b>
          a palette over your whole machine. type, hit enter, the file opens.
        </div>
        <div className="fact">
          <b>in place, not copied</b>
          files are indexed where they live. no vault, no mirror, no duplicate
          disk usage.
        </div>
        <div className="fact">
          <b>targets, not benchmarks</b>
          warm p95 under 300 ms at a million files. a goal until measured and
          published.
        </div>
        <div className="fact">
          <b>nothing to download yet</b>
          the installer lands the day the targets are measured. until then this
          page is the whole product.
        </div>
      </section>

      <footer className="container colophon">
        <span>©2026 navigate · local-first, forever</span>
        <span>
          variants: <a href="/">reference</a> ·{" "}
          <a href="/editorial">editorial</a> · <a href="/terminal">terminal</a>
        </span>
      </footer>
    </main>
  );
}
