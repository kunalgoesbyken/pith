import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://pithtype.com',
  trailingSlash: 'never',
  security: {
    csp: {
      styleDirective: { resources: ["'self'", { resource: "'unsafe-inline'", kind: 'attribute' }] },
    },
  },
});
