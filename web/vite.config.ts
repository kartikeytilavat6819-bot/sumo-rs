import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [react()],
  test: {
    environment: 'node',
    include: ['src/**/*.test.{ts,tsx}'],
    // App.test.tsx reads styles.css?raw to check the contrast and type floor.
    css: { include: [/styles.css/] },
  },
});
