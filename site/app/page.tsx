import "./reference.css";

export default function ReferenceVariant() {
  return (
    <main className="variant-reference">
      <div className="container corner">
        <a className="wordmark" href="/">
          navigate
        </a>
        <nav>
          <a href="/editorial">editorial variant</a>
          <a href="/terminal">terminal variant</a>
        </nav>
      </div>

      <header className="container hero">
        <h1 className="lockup">
          naviga<span className="drop">t</span>e
        </h1>
        <p className="lead">
          a <a className="stamp" href="#local">local search engine</a> for your{" "}
          <a className="stamp" href="#how">whole machine</a>. every file, one
          keystroke away.
        </p>
        <p className="warning">
          <strong>pre-product.</strong> most numbers below are targets, not
          benchmarks. a measured row is marked measured and links to the
          hardware and method used.
        </p>
        <div className="actions">
          <a className="button primary" href="/terminal">
            try the search demo
          </a>
          <a className="button" href="#targets">
            see the targets
          </a>
        </div>
      </header>

      <section id="local" className="container band">
        <h2>really local</h2>
        <p className="honest-note" style={{ marginBlockEnd: "34px" }}>
          the release binary links no http client. that is the whole privacy
          policy.
        </p>
        <div className="facts">
          <div className="fact">
            <b className="zero">0</b>
            <span>network calls. none. ever.</span>
          </div>
          <div className="fact">
            <b className="zero">0</b>
            <span>telemetry, accounts, or sign-ins.</span>
          </div>
          <div className="fact">
            <b>$0</b>
            <span>running cost. free, as in your own disk.</span>
          </div>
          <div className="fact">
            <b>100%</b>
            <span>of your files stay on your machine.</span>
          </div>
        </div>
      </section>

      <section id="how" className="container band">
        <h2>how it works</h2>
        <div className="steps" style={{ marginBlockStart: "34px" }}>
          <div>
            <p className="n">01</p>
            <h3>scan</h3>
            <p>
              it walks your drives in place. no copying, no cloud mirror, no
              vault. files stay exactly where they are.
            </p>
          </div>
          <div>
            <p className="n">02</p>
            <h3>index</h3>
            <p>
              names, paths, sizes, dates for everything. full text for
              documents. one local sqlite database you can delete and rebuild
              any time.
            </p>
          </div>
          <div>
            <p className="n">03</p>
            <h3>search</h3>
            <p>
              press ctrl+k anywhere. deterministic ranking: same query, same
              answer, same order, every single time.
            </p>
          </div>
        </div>
      </section>

      <section id="targets" className="container band">
        <h2>targets, not benchmarks</h2>
        <p className="honest-note" style={{ marginBlockStart: "12px" }}>
          every number here is a design goal until measured. measured rows say
          so and link to the hardware and method used.
        </p>
        <table style={{ marginBlockStart: "26px" }}>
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
                <a href="https://github.com/donyelqt/Navigate/blob/main/docs/PERFORMANCE.md">
                  method
                </a>
              </td>
            </tr>
          </tbody>
        </table>
      </section>

      <section id="download" className="container band">
        <h2>download</h2>
        <p className="honest-note" style={{ marginBlockStart: "12px" }}>
          nothing to download yet. no fake buttons, no waitlist theater. the
          first installer lands here the day the targets above are measured.
          until then, this section stays empty on purpose.
        </p>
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
