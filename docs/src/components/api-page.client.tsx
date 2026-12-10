'use client';

import { defineClientConfig } from 'fumadocs-openapi/ui/client';
import { rdfMediaAdapters } from '@/lib/media-adapters';

export default defineClientConfig({
  mediaAdapters: rdfMediaAdapters,
});
