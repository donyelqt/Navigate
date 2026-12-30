import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "navigate · every file, one keystroke away",
  description:
    "a local search engine for your whole computer. no cloud, no ai, no accounts, zero network calls. rust core, deterministic ranking.",
};

export const viewport = {
  themeColor: "#090909",
};

export default function RootLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <html lang="en">
      <body>
        {/* shared ink filter: roughens every .stamp word */}
        <svg width="0" height="0" aria-hidden="true">
          <filter id="ink-rough">
            <feTurbulence
              type="fractalNoise"
              baseFrequency="0.05 0.08"
              numOctaves="2"
              seed="11"
              result="n"
            />
            <feDisplacementMap
              in="SourceGraphic"
              in2="n"
              scale="2.6"
              xChannelSelector="R"
              yChannelSelector="G"
            />
          </filter>
        </svg>
        <div className="grain" aria-hidden="true" />
        <div className="sheet">{children}</div>
      </body>
    </html>
  );
}
