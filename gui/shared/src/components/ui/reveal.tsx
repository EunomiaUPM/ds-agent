import type { ReactNode } from "react";

/** How long what appears waits for what leaves (both take 350 ms). */
const ENTER_DELAY_MS = 150;

export const enterDelay = (show: boolean) => ({ transitionDelay: show ? `${ENTER_DELAY_MS}ms` : "0ms" });

export const fade = (show: boolean) =>
  `transition-opacity duration-[350ms] ease-out ${show ? "opacity-100" : "opacity-0"}`;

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
    style={enterDelay(show)}
    className={`grid transition-[grid-template-rows,opacity] duration-[350ms] ease-out ${
      show ? "grid-rows-[1fr] opacity-100" : "grid-rows-[0fr] opacity-0"
    }`}
  >
    <div className="min-h-0 overflow-hidden">
      <div className={className}>{children}</div>
    </div>
  </div>
);
