// Regenerate the checked-in fuzz seeds. Run from the `fuzz/` directory:
//   node generate_seeds.mjs
// Seeds are inputs only; findings/ subdirectories are preserved.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
const dirs = {
  query_parse: join(root, "corpus/query_parse"),
  fingerprint: join(root, "corpus/fingerprint"),
  search: join(root, "corpus/search"),
};

for (const dir of Object.values(dirs)) mkdirSync(dir, { recursive: true });

const querySeeds = {
  "empty.txt": "",
  "simple.txt": "hello world",
  "quoted_phrase.txt": '"hello world"',
  "unbalanced_quote.txt": '"foo',
  "single_quotes.txt": "'foo bar' baz",
  "empty_quotes.txt": '""',
  "backslash_word.txt": "foo\\bar",
  "backslash_phrase.txt": '"a\\\\b"',
  "type_only.txt": "type:pdf",
  "type_empty.txt": "type:",
  "type_case.txt": "type:TXT",
  "type_compound.txt": "type:tar.gz",
  "size_only.txt": "size:>10mb",
  "size_overflow.txt": "size:>99999999999999999999gb",
  "size_i64_max_gb.txt": "size:>9223372036854775807gb",
  "size_zero.txt": "size:>0b",
  "date_only.txt": "date:>2026-01-01",
  "bare_date.txt": "2026-01-01",
  "date_invalid_calendar.txt": "date:>2026-02-30",
  "date_leap.txt": "date:>2024-02-29",
  "date_boundary.txt": "date:<0000-01-01",
  "date_min_year.txt": "date:>0000-01-01",
  "date_overflow_year.txt": "date:>9999-12-31",
  "filters_mixed.txt": "type:pdf size:>10mb date:<2026-01-01 term",
  "sixteen_tokens.txt": Array.from({ length: 16 }, (_, i) => `w${i}`).join(" "),
  "seventeen_tokens.txt": Array.from({ length: 17 }, (_, i) => `w${i}`).join(" "),
  "token64.txt": "a".repeat(64),
  "token65.txt": "a".repeat(65),
  "phrase62.txt": `"${"x".repeat(62)}"`,
  "phrase63.txt": `"${"x".repeat(63)}"`,
  "nul_char.txt": "abc\0def ghi",
  "control.txt": "a\x01b\tc\nd",
  "unicode_whitespace.txt": "a\u00A0b\u2003c",
  "multibyte.txt": "h\u00E9llo w\u00F6rld \u2615",
  "emoji_vs16.txt": "\u{1F680}\u270A\uFE0F text",
  "rtl_override.txt": "abc\u202Edef ghi",
  "combining.txt": "e\u0301clair",
  "zero_width_type.txt": "type:txt\u200B",
  "tauri512.txt": "a".repeat(512),
  "tauri513.txt": "a".repeat(513),
};

const fingerprintSeeds = {
  "empty.txt": "",
  "root.txt": "/",
  "double_slash.txt": "//",
  "drive_slash.txt": "c:/",
  "drive_backslash.txt": "c:\\",
  "unc.txt": "\\\\server\\share\\file.txt",
  "duplicates.txt": "a///b//c",
  "trailing_slash.txt": "a/b/",
  "case.txt": "C:\\Users\\You\\File.TXT",
  "dot.txt": "a/./b",
  "dotdot.txt": "a/../b",
  "nul_char.txt": "a\0b",
  "control.txt": "a\x01b",
  "unicode.txt": "\u00C4/\u00D6/\u00DC/\u2615",
  "relative.txt": "a\\b\\c.txt",
  "only_slashes.txt": "///",
  "trailing_space.txt": "a/b ",
  "long.txt": `/${"x".repeat(5000)}`,
};

const searchSeeds = {
  ...querySeeds,
  "filters_only.txt": "type:pdf",
  "bare_date_search.txt": "2026-01-01",
  "invalid_calendar_search.txt": "date:>2026-02-30",
  "size_overflow_search.txt": "size:>99999999999999999999gb",
  "type_case_search.txt": "type:TXT",
  "type_compound_search.txt": "type:tar.gz",
  "typo_with_filters.txt": "type:exe ab",
  "typo_without_filters.txt": "ab",
  "needle.txt": "needle",
  "many_needles.txt": "needle alpha",
  "empty_search.txt": "",
};

for (const [name, content] of Object.entries(querySeeds)) {
  writeFileSync(join(dirs.query_parse, name), content, "utf8");
}
for (const [name, content] of Object.entries(fingerprintSeeds)) {
  writeFileSync(join(dirs.fingerprint, name), content, "utf8");
}
for (const [name, content] of Object.entries(searchSeeds)) {
  writeFileSync(join(dirs.search, name), content, "utf8");
}

// Invalid UTF-8 must be skipped by the harness, not passed to the API.
writeFileSync(join(dirs.query_parse, "invalid_utf8.bin"), Buffer.from([0x61, 0xff, 0x20, 0x70]));
writeFileSync(join(dirs.fingerprint, "invalid_utf8.bin"), Buffer.from([0x2f, 0xff, 0x61]));
writeFileSync(join(dirs.search, "invalid_utf8.bin"), Buffer.from([0x74, 0x79, 0x70, 0x65, 0xff, 0x3a, 0x70, 0x64, 0x66]));