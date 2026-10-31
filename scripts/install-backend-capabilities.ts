import { readFileSync } from 'node:fs';
import { installCapabilities } from '../src/lib/capabilities.ts';
installCapabilities(JSON.parse(readFileSync(new URL('../src/lib/fixtures/backend-contract.json', import.meta.url),'utf8')).capabilities);
