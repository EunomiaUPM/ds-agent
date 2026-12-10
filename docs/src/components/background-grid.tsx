import React from 'react';

export function BackgroundGrid() {
  return (
    <div className="pointer-events-none fixed inset-0 z-[-1] h-screen w-screen overflow-hidden bg-background">
      {/* Architectural grid with radial fade */}
      <div
        className="absolute inset-0 h-full w-full bg-[linear-gradient(to_right,#80808014_1px,transparent_1px),linear-gradient(to_bottom,#80808014_1px,transparent_1px)] bg-[size:32px_32px]"
        style={{
          maskImage:
            'radial-gradient(ellipse 85% 65% at 50% 20%, #000 45%, transparent 100%)',
          WebkitMaskImage:
            'radial-gradient(ellipse 85% 65% at 50% 20%, #000 45%, transparent 100%)',
        }}
      />

      {/* Ambient cosmic auroras matching Eunomia UI */}
      <div className="animate-aurora absolute -top-28 left-1/2 -ml-[340px] h-[420px] w-[680px] rounded-full bg-indigo-500/15 blur-[130px]" />
      <div className="animate-aurora-delayed absolute top-1/4 -right-32 h-[360px] w-[420px] rounded-full bg-cyan-500/10 blur-[130px]" />
      <div className="animate-aurora absolute bottom-0 -left-32 h-[360px] w-[420px] rounded-full bg-violet-500/10 blur-[130px]" />
    </div>
  );
}
