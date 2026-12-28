import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// The output is below the build directory of tools/build, where it can be replaced
export default defineConfig({
  plugins: [react()],
  build: { outDir: "../../../.build/desktop/ui", emptyOutDir: true, target: "safari16", chunkSizeWarningLimit: 1000 },
});
