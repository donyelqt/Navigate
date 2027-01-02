import "./reference.css";
import ReferenceCanvas from "./ReferenceCanvas";

const DOWNLOAD =
  "https://github.com/donyelqt/Navigate/releases/download/v0.1.1/Navigate_0.1.1_x64-setup.exe";
const RELEASE = "https://github.com/donyelqt/Navigate/releases/tag/v0.1.1";
const REPO = "https://github.com/donyelqt/Navigate";

export default function ReferenceVariant() {
  return (
    <main className="variant-reference">
      <header className="hero" id="top">
        <div className="hero-field" aria-hidden="true">
          <ReferenceCanvas />
        </div>
        <div className="container hero-corner">
          <a className="wordmark" href="/">
            navigate
          </a>
          <nav className="corner-links" aria-label="Project links">
            <a href={REPO}>github</a>
            <a href={RELEASE}>release</a>
          </nav>
        </div>

        <div className="container hero-copy">
          <p className="hero-kicker">
            local search engine <span className="red">/</span> rust core{" "}
            <span className="red">/</span> sqlite index{" "}
            <span className="red">/</span> zero network
          </p>
          <h1 className="lockup">
            <span className="lockup-word">NAVIGATE</span>
            <svg
              className="lockup-drop"
              viewBox="0 0 100 100"
              aria-hidden="true"
            >
              <path
                fill="currentColor"
                d="M50 3 C64 24 84 38 84 62 A34 34 0 0 1 16 62 C16 38 36 24 50 3 Z"
              />
            </svg>
          </h1>
          <p className="lead">
            every file, one keystroke away. a local search engine for your{" "}
            <span className="mark">whole machine</span>. no cloud, no ai, no
            accounts.
          </p>
          <p className="warning">
            <strong>unsigned pre-1.0.</strong> windows may show a SmartScreen
            warning. verify the installer against SHA256SUMS.txt before running
            it.
          </p>
          <div className="actions">
            <a className="button primary" href={DOWNLOAD}>
              download v0.1.1 (windows)
            </a>
            <a className="button" href="/terminal">
              try the search demo
            </a>
            <a className="button ghost" href={RELEASE}>
              checksums
            </a>
          </div>
          <p className="release-line">
            <span className="prompt">~/navigate</span>
            <span>v0.1.1</span>
            <span>Navigate_0.1.1_x64-setup.exe</span>
            <span>2,809,533 bytes</span>
            <span>unsigned</span>
          </p>
        </div>
      </header>

      <section id="fast" className="container band">
        <div className="section-head">
          <h2>really fast</h2>
          <span className="tag">measured</span>
        </div>
        <p className="note">
          paged query over 100,000 rows, limit 100, 100 runs. measured
          2027-01-02 on i5-12500H.{" "}
          <a href={`${REPO}/blob/main/docs/PERFORMANCE.md`}>method</a>.
        </p>
        <div className="bench" aria-label="Measured paged query percentiles">
          <div className="bench-row">
            <span className="bench-label">p50</span>
            <div className="bench-bar">
              <i style={{ width: "14.3%" }} />
            </div>
            <span className="bench-value">43 ms</span>
          </div>
          <div className="bench-row">
            <span className="bench-label">p95</span>
            <div className="bench-bar">
              <i style={{ width: "17.7%" }} />
            </div>
            <span className="bench-value">53 ms</span>
          </div>
          <div className="bench-row">
            <span className="bench-label">p99</span>
            <div className="bench-bar">
              <i style={{ width: "19.3%" }} />
            </div>
            <span className="bench-value">58 ms</span>
          </div>
          <div className="bench-row gate">
            <span className="bench-label">gate threshold</span>
            <div className="bench-bar">
              <i style={{ width: "100%" }} />
            </div>
            <span className="bench-value">300 ms</span>
          </div>
        </div>
      </section>

      <section id="local" className="container band">
        <div className="section-head">
          <h2>really local</h2>
          <span className="tag">0 bytes leave</span>
        </div>
        <p className="note">
          the release binary links no http client. that is the whole privacy
          policy.
        </p>
        <div className="ledger">
          <div>
            <b>0</b>
            <span>network calls. none. ever.</span>
          </div>
          <div>
            <b>0</b>
            <span>telemetry, accounts, or sign-ins.</span>
          </div>
          <div>
            <b>$0</b>
            <span>running cost. free, as in your own disk.</span>
          </div>
          <div>
            <b>100%</b>
            <span>of your files stay on your machine.</span>
          </div>
        </div>
      </section>

      <section id="how" className="container band">
        <div className="section-head">
          <h2>how it works</h2>
          <span className="tag">one local index</span>
        </div>
        <div className="flow">
          <div className="flow-row">
            <span className="flow-n">01</span>
            <h3>scan</h3>
            <p>
              it walks your drives in place. no copying, no cloud mirror, no
              vault. files stay exactly where they are.
            </p>
          </div>
          <div className="flow-row">
            <span className="flow-n">02</span>
            <h3>index</h3>
            <p>
              names, paths, sizes, dates for everything. full text for
              documents. one local sqlite database you can delete and rebuild
              any time.
            </p>
          </div>
          <div className="flow-row">
            <span className="flow-n">03</span>
            <h3>search</h3>
            <p>
              press ctrl+k anywhere. deterministic ranking: same query, same
              answer, same order, every single time.
            </p>
          </div>
        </div>
      </section>

      <section id="query" className="container band">
        <div className="section-head">
          <h2>typed filters</h2>
          <span className="tag">no query language tax</span>
        </div>
        <div className="code" aria-label="Query examples">
          <div>
            <span className="tk">type:</span>exe invoice
          </div>
          <div>
            <span className="tk">size:</span>&gt;10mb{" "}
            <span className="tk">size:</span>&lt;1kb
          </div>
          <div>
            <span className="tk">date:</span>&gt;=2025-01-01
          </div>
          <div>&quot;exact phrase&quot; quarterly report</div>
        </div>
        <div className="palette-mock" aria-hidden="true">
          <div className="palette-mock-bar">
            <b>ctrl+k</b> · search your whole machine ·{" "}
            <span>try the live palette at /terminal</span>
          </div>
          <div className="palette-mock-row">
            <span className="ext">PDF</span>
            <span>quarterly-report.pdf</span>
            <span className="path">~/work/2025/</span>
          </div>
          <div className="palette-mock-row">
            <span className="ext">MD</span>
            <span>notes.md</span>
            <span className="path">~/notes/</span>
          </div>
          <div className="palette-mock-row">
            <span className="ext">TXT</span>
            <span>roadmap.txt</span>
            <span className="path">~/nested/</span>
          </div>
        </div>
      </section>

      <section id="targets" className="container band">
        <div className="section-head">
          <h2>targets, honestly labeled</h2>
          <span className="tag">no invented proof</span>
        </div>
        <p className="note">
          every number here is a design goal until measured. measured rows say
          so and link to the hardware and method used.
        </p>
        <table>
          <thead>
            <tr>
              <th>goal</th>
              <th>target / measured</th>
            </tr>
          </thead>
          <tbody>
            <tr>
              <td className="first">warm search, p95, at 1,000,000 files</td>
              <td>under 300 ms</td>
            </tr>
            <tr>
              <td className="first">first full index, 500 gb drive</td>
              <td>under 30 min</td>
            </tr>
            <tr>
              <td className="first">installer size</td>
              <td>under 10 mb</td>
            </tr>
            <tr>
              <td className="first">idle cpu</td>
              <td>
                measured: 0.047 s desktop CPU over 5 min{" "}
                <a href={`${REPO}/blob/main/docs/PERFORMANCE.md`}>method</a>
              </td>
            </tr>
          </tbody>
        </table>
      </section>

      <section id="download" className="container band">
        <div className="section-head">
          <h2>install</h2>
          <span className="tag">unsigned</span>
        </div>
        <div className="code" aria-label="Release files">
          <div>Navigate_0.1.1_x64-setup.exe   2,809,533 bytes</div>
          <div>SHA256SUMS.txt                 SHA-256 for the installer</div>
        </div>
        <p className="note">
          windows 11 · x64 · unsigned. uninstall removes the app and keeps app
          data under %APPDATA%\com.donelqt.navigate.
        </p>
        <div className="actions">
          <a className="button primary" href={DOWNLOAD}>
            download v0.1.1
          </a>
          <a className="button" href={`${REPO}/releases/tag/v0.1.1`}>
            release notes
          </a>
          <a className="button ghost" href={`${REPO}/blob/main/docs/PERFORMANCE.md`}>
            performance method
          </a>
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
