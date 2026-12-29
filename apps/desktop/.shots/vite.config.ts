import path from "path"; import { defineConfig } from "vite"; import react from "@vitejs/plugin-react"; import tailwindcss from "@tailwindcss/vite";
const dir = path.resolve(__dirname), root = path.resolve(__dirname, "..");
export default defineConfig({ root, cacheDir: "/tmp/vite-shots", plugins: [react(), tailwindcss()], worker: { format: "es" },
  define: { "import.meta.env.VITE_CLERK_PUBLISHABLE_KEY": '"pk"', "import.meta.env.VITE_CONVEX_URL": '"https://demo.invalid"' },
  resolve: { alias: [ { find: "@clerk/clerk-react", replacement: dir + "/clerk.tsx" }, { find: "@clerk/clerk-js", replacement: dir + "/clerk.tsx" }, { find: "convex/react", replacement: dir + "/convex.tsx" }, { find: "@", replacement: root + "/src" } ].map((a) => a.find === "@" ? { find: /^@\//, replacement: a.replacement + "/" } : a) },
  server: { port: 1425, strictPort: true, hmr: false } });
