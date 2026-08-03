import type { Config } from "tailwindcss";

// Match WorkScanner web app's monochrome design language:
// white background, monospace headings, black/white with minimal color, thin-border cards.
export default {
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      fontFamily: {
        mono: ["Inconsolata", "ui-monospace", "SFMono-Regular", "Menlo", "monospace"],
      },
    },
  },
  plugins: [],
} satisfies Config;
