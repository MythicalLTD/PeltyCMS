import type { ReactNode } from "react";
import { DotsThreeIcon } from "@phosphor-icons/react";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { useI18n } from "@/lib/i18n";

/**
 * Row actions for lists: the main action stays visible, the rest sit behind "More".
 * A popover, not a dropdown menu, so the entries can be dialogs with their own trigger:
 * the popover stays mounted under an open dialog.
 */
export function RowMenu({ main, label, children }: { main?: ReactNode; /** What the row is, for screen readers. */ label: string; children: ReactNode }) {
  const { t } = useI18n();
  return (
    <div className="flex items-center justify-end gap-2 max-md:ml-auto">
      {main}
      <Popover>
        <PopoverTrigger asChild><Button size="icon" variant="ghost" className="size-8 pointer-coarse:size-11" aria-label={`${t("common.more")}: ${label}`}><DotsThreeIcon weight="bold" aria-hidden /></Button></PopoverTrigger>
        <PopoverContent align="end" className="flex w-60 flex-col gap-0.5 p-1 [&>button]:w-full [&>button]:justify-start [&>button]:border-0 [&>button]:bg-transparent [&>button]:font-normal [&>button]:shadow-none [&>button:hover]:bg-accent">
          {children}
        </PopoverContent>
      </Popover>
    </div>
  );
}
