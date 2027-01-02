import "./editorial.css";

export default function EditorialVariant() {
  return (
    <main className="variant-editorial">
      <div className="container top">
        <span>navigate, a local search engine</span>
        <nav>
          <a href="/">reference variant</a>
          <a href="/terminal">terminal variant</a>
        </nav>
      </div>

      <div className="container rule red" />

      <header className="container hero">
        <p className="kicker">
          pre-product. targets only. no benchmarks exist yet, and none will be
          invented.
        </p>
        <h1>
          your files were always on your machine. your{" "}
          <em>search</em> should be too.
        </h1>
        <p className="sub">
          windows search is slow, partial, and partly a cloud service.
          navigate indexes <strong>everything</strong>, in place, into one
          local sqlite database, and answers from a keystroke.{" "}
          <strong>no cloud. no ai. no accounts.</strong>
        </p>
      </header>

      <div className="container rule" />

      <section className="container chapter">
        <p className="no">01 — local</p>
        <div>
          <h2>the privacy policy is the dependency graph</h2>
          <p>
            the release binary links no http client. it cannot phone home,
            because the code to do it does not exist in the binary. no
            telemetry, no accounts, no update checker. your index lives in
            your app-data folder, protected by your disk encryption, and is
            deletable at any time.
          </p>
        </div>
      </section>

      <div className="container rule" />

      <section className="container chapter">
        <p className="no">02 — deterministic</p>
        <div>
          <h2>same query, same order, every time</h2>
          <p>
            ranking is a fixed formula, not a model. filename beats path beats
            content. ties break by recency, then alphabet. nothing is
            probabilistic, nothing is personalized, and nothing is hidden:
            the result order is a pure function of your query and your disk.
          </p>
        </div>
      </section>

      <div className="container rule" />

      <section className="container chapter">
        <p className="no">03 — ledger</p>
        <div>
          <h2>targets, honestly labeled</h2>
          <p>
            these are design goals. measured rows are marked measured and link
            to the hardware and methodology; the rest stay targets.
          </p>
          <table className="ledger">
            <tbody>
              <tr>
                <td>warm search p95 at a million files</td>
                <td>under 300 ms</td>
              </tr>
              <tr>
                <td>first full index, 500 gb</td>
                <td>under 30 min</td>
              </tr>
              <tr>
                <td>installer</td>
                <td>under 10 mb</td>
              </tr>
              <tr>
                <td>idle cpu</td>
                <td>
                  measured: 0.047 s desktop CPU over 5 min{" "}
                  <a href="https://github.com/donyelqt/Navigate/blob/main/docs/PERFORMANCE.md">
                    method
                  </a>
                </td>
              </tr>
              <tr>
                <td>download section today</td>
                <td>empty, on purpose</td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <div className="container rule red" />

      <footer className="container colophon">
        <span>©2026 navigate · local-first, forever</span>
        <span>
          variants: <a href="/">reference</a> · <a href="/editorial">editorial</a>{" "}
          · <a href="/terminal">terminal</a>
        </span>
      </footer>
    </main>
  );
}
