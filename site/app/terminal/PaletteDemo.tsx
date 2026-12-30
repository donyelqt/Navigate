"use client";

import { useMemo, useState } from "react";

type Entry = { path: string; kind: string };

const FIXTURES: Entry[] = [
  { path: "C:\\Users\\you\\Downloads\\invoice_2026_11.pdf", kind: "pdf" },
  { path: "C:\\Users\\you\\Downloads\\invoice_2026_10.pdf", kind: "pdf" },
  { path: "C:\\Users\\you\\Documents\\thesis\\chapter_3_final_FINAL.docx", kind: "docx" },
  { path: "C:\\Users\\you\\Documents\\thesis\\chapter_3_final.docx", kind: "docx" },
  { path: "C:\\Users\\you\\Pictures\\Screenshots\\Screenshot 2026-11-03 142017.png", kind: "image" },
  { path: "C:\\Users\\you\\Pictures\\Screenshots\\Screenshot 2026-12-18 091404.png", kind: "image" },
  { path: "D:\\projects\\navigate\\crates\\core\\src\\search.rs", kind: "code" },
  { path: "D:\\projects\\navigate\\crates\\core\\src\\scanner.rs", kind: "code" },
  { path: "D:\\projects\\navigate\\docs\\PRD.md", kind: "text" },
  { path: "D:\\projects\\navigate\\docs\\ARCHITECTURE.md", kind: "text" },
  { path: "D:\\backups\\2025\\tax_return_2025.pdf", kind: "pdf" },
  { path: "D:\\games\\saves\\profile.sav", kind: "binary" },
  { path: "C:\\Users\\you\\Music\\demo_master_03.wav", kind: "binary" },
  { path: "D:\\notes\\standup_2026_12_29.md", kind: "text" },
  { path: "D:\\notes\\ideas.md", kind: "text" },
  { path: "C:\\Users\\you\\Videos\\render_final_v2.mp4", kind: "binary" },
  { path: "D:\\projects\\navigate\\site\\app\\page.tsx", kind: "code" },
  { path: "D:\\projects\\old\\archive.zip", kind: "binary" },
  { path: "C:\\Users\\you\\Documents\\lease_agreement_signed.pdf", kind: "pdf" },
  { path: "D:\\design\\navigate_wordmark_v1.png", kind: "image" },
  { path: "D:\\design\\navigate_wordmark_v2.png", kind: "image" },
  { path: "C:\\Users\\you\\Documents\\recipes\\adobo.md", kind: "text" },
  { path: "D:\\firmware\\esp32\\build\\bootloader.bin", kind: "binary" },
  { path: "C:\\Users\\you\\Desktop\\todo.txt", kind: "text" },
];

function highlight(path: string, needle: string) {
  if (!needle) return path;
  const i = path.toLowerCase().indexOf(needle);
  if (i === -1) return path;
  return (
    <>
      {path.slice(0, i)}
      <mark>{path.slice(i, i + needle.length)}</mark>
      {path.slice(i + needle.length)}
    </>
  );
}

export default function PaletteDemo() {
  const [q, setQ] = useState("");
  const needle = q.trim().toLowerCase();
  const rows = useMemo(
    () =>
      FIXTURES.filter(
        (f) =>
          !needle ||
          f.path.toLowerCase().includes(needle) ||
          f.kind.includes(needle),
      ),
    [needle],
  );

  return (
    <div className="palette">
      <label className="sr-only" htmlFor="demo-q">
        filter the demo files
      </label>
      <input
        id="demo-q"
        type="text"
        value={q}
        placeholder="type to filter. try: invoice, final, code"
        onChange={(e) => setQ(e.target.value)}
        autoComplete="off"
        spellCheck={false}
      />
      <div className="meta">
        <span>
          {rows.length} of {FIXTURES.length} files
        </span>
        <span>demo fixture, not your disk</span>
      </div>
      {rows.length > 0 ? (
        <ol>
          {rows.map((f) => (
            <li key={f.path}>
              <span className="path">{highlight(f.path, needle)}</span>
              <span className="kind">{f.kind}</span>
            </li>
          ))}
        </ol>
      ) : (
        <p className="empty">
          no matches. the real thing searches 30,000x more files than this.
        </p>
      )}
    </div>
  );
}
