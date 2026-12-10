import type { BaseLayoutProps } from 'fumadocs-ui/layouts/shared';
import { withBasePath } from '@/lib/base-path';

export function baseOptions(): BaseLayoutProps {
  return {
    githubUrl: 'https://github.com/EunomiaUPM/ds-agent',
    nav: {
      title: (
        <span className="inline-flex items-center gap-2 font-semibold tracking-tight">
          <img
            src={withBasePath('/brand/dsagent_logo_light.svg')}
            alt="Eunomia DS-Agent"
            className="hidden h-5 w-auto dark:block"
          />
          <img
            src={withBasePath('/brand/dsagent_logo_dark.svg')}
            alt="Eunomia DS-Agent"
            className="block h-5 w-auto dark:hidden"
          />
          <span className="shrink-0 whitespace-nowrap rounded-md border border-indigo-500/30 bg-indigo-500/10 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-indigo-500 dark:text-indigo-300">
            2025-1
          </span>
        </span>
      ),
    },
    links: [
      {
        text: 'Docs',
        url: '/docs',
        active: 'nested-url',
      },
      {
        text: 'Deployment',
        url: '/docs/deployment',
      },
      {
        text: 'Tutorials',
        url: '/docs/tutorials',
      },
      {
        text: 'Jupyter',
        url: '/docs/jupyter-tutorials',
      },
      {
        text: 'Eunomia Hub',
        url: 'https://eunomia.dit.upm.es/',
        external: true,
      },
      {
        text: 'Heimdall',
        url: 'https://github.com/EunomiaUPM/heimdall',
        external: true,
      },
    ],
  };
}
