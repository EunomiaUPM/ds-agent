import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { createOpenAPI } from 'fumadocs-openapi/server';
import { generateFiles } from 'fumadocs-openapi';
import { OPENAPI_MODULES } from '../lib/openapi';

const ROOT_OUT = './content/docs/api-reference';
rmSync(ROOT_OUT, { recursive: true, force: true });
mkdirSync(ROOT_OUT, { recursive: true });

writeFileSync(
  `${ROOT_OUT}/meta.json`,
  JSON.stringify(
    {
      title: 'OpenAPI Reference',
      defaultOpen: false,
      pages: OPENAPI_MODULES.map((m) => m.slug),
    },
    null,
    2,
  ) + '\n',
);

for (const mod of OPENAPI_MODULES) {
  const outDir = `${ROOT_OUT}/${mod.slug}`;
  mkdirSync(outDir, { recursive: true });

  const instance = createOpenAPI({
    input: [...mod.inputs],
  });

  await generateFiles({
    input: instance,
    output: outDir,
    includeDescription: true,
    per: 'tag',
  });

  writeFileSync(
    `${outDir}/meta.json`,
    JSON.stringify(
      {
        title: mod.title,
        defaultOpen: false,
        pages: ['...'],
      },
      null,
      2,
    ) + '\n',
  );
}
