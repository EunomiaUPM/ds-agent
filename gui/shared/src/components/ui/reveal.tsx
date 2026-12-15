import type { ReactNode } from "react";

export const fade = (show: boolean) =>
  `transition-opacity duration-150 ease-out motion-reduce:transition-none ${show ? "opacity-100" : "opacity-0"}`;

/** Unfolds `children` when `show` and folds them away otherwise, height and opacity alike. */
export const Reveal = ({
  show,
  className = "",
  children,
}: {
  show: boolean;
  className?: string;
  children: ReactNode;
}) => (
  <div
    aria-hidden={!show}
    {...(show ? {} : { inert: "" })}
    className={`grid transition-[grid-template-rows,opacity] duration-150 ease-out motion-reduce:transition-none ${
      show ? "grid-rows-[1fr] opacity-100" : "grid-rows-[0fr] opacity-0"
    }`}
  >
    <div className="min-h-0 overflow-hidden">
      <div className={className}>{children}</div>
    </div>
  </div>
);
