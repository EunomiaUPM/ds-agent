import defaultMdxComponents from 'fumadocs-ui/mdx';
import { Accordions, Accordion } from 'fumadocs-ui/components/accordion';
import { Callout } from 'fumadocs-ui/components/callout';
import { Cards, Card } from 'fumadocs-ui/components/card';
import { Files, Folder, File } from 'fumadocs-ui/components/files';
import { Steps, Step } from 'fumadocs-ui/components/steps';
import { Tabs, Tab } from 'fumadocs-ui/components/tabs';
import { TypeTable } from 'fumadocs-ui/components/type-table';
import type { MDXComponents } from 'mdx/types';
import { APIPage } from '@/components/api-page';
import { ConsoleScreenshot, FlowDiagram, LevelBadge } from '@/components/docs-visuals';

export function getMDXComponents(components?: MDXComponents): MDXComponents {
  return {
    ...defaultMdxComponents,
    APIPage,
    Accordions,
    Accordion,
    Callout,
    Cards,
    Card,
    Files,
    Folder,
    File,
    Steps,
    Step,
    Tabs,
    Tab,
    TypeTable,
    ConsoleScreenshot,
    FlowDiagram,
    LevelBadge,
    ...components,
  };
}
