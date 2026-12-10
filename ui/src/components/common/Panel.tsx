import type { ReactNode, HTMLAttributes } from "react";
import { cn } from "@/utils/cn";

interface PanelProps extends HTMLAttributes<HTMLElement> {
  children: ReactNode;
  className?: string;
  /** Padding of the inner content wrapper. Defaults to `p-6`. Compact toolbars
   *  pass `p-2`-sized values instead of piling a second padding on the section. */
  bodyClassName?: string;
}

export function Panel({ children, className, bodyClassName, ...props }: PanelProps) {
  return (
    <section 
      className={cn("glass transition-all hover:border-white/20", className)} 
      {...props}
    >
      <div className={cn("p-6", bodyClassName)}>
        {children}
      </div>
    </section>
  );
}
