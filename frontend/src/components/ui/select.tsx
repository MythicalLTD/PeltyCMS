import * as React from "react"
import { createPortal } from "react-dom"
import { cn } from "@/lib/utils"
import { CheckIcon, CaretDownIcon as ChevronDownIcon, PlusIcon } from "@phosphor-icons/react"
import { Popover as PopoverPrimitive } from "radix-ui"
import { toast } from "sonner"

import { Button } from "@/components/ui/button"
import { Command, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList, CommandSeparator } from "@/components/ui/command"
import { afterReload, CreateDialogHost, CreateNameForm, type SelectCreate } from "@/components/ui/create"
import { PopoverContent } from "@/components/ui/popover"
import { useI18n } from "@/lib/i18n"

/** Outside dialogs, shorter lists open without the search row. */
const SEARCH_FROM = 8

interface SelectState {
  value: string
  pick: (value: string) => void
  /** Picks an item that was just created, or says why it is not in this list. */
  pickCreated: (value: string, notListed: string) => void
  optionsRef: React.RefObject<React.ReactNode>
  /** Search text handed to the open create dialog, null while there is none. */
  creating: string | null
  setCreating: (name: string | null) => void
  open: boolean
  setOpen: (open: boolean) => void
  disabled: boolean
  query: string
  setQuery: (query: string) => void
  listId: string
  labelNode: HTMLElement | null
  setLabelNode: (node: HTMLElement | null) => void
}

const SelectContext = React.createContext<SelectState | null>(null)
/** "label" = the hidden copy that only feeds the trigger text, "list" = the visible options. */
const ModeContext = React.createContext<"label" | "list">("list")

function useSelect() {
  const ctx = React.useContext(SelectContext)
  if (!ctx) throw new Error("Select parts must be used inside <Select>")
  return ctx
}

const fold = (s: string) => s.normalize("NFKD").replace(/[\u0300-\u036f]/g, "").toLowerCase()

/** Every typed word must appear in the option's text. The id in `value` is never searched. */
export function matchOption(_value: string, search: string, keywords: string[] = []): number {
  const text = fold(keywords.join(" "))
  return fold(search).split(/\s+/).every((word) => text.includes(word)) ? 1 : 0
}

function textOf(node: React.ReactNode): string {
  if (typeof node === "string" || typeof node === "number") return String(node)
  if (Array.isArray(node)) return node.map(textOf).join("")
  if (React.isValidElement<{ children?: React.ReactNode }>(node)) return textOf(node.props.children)
  return ""
}

function Select({ value, defaultValue, onValueChange, disabled = false, children }: {
  value?: string
  defaultValue?: string
  onValueChange?: (value: string) => void
  disabled?: boolean
  children?: React.ReactNode
}) {
  const [inner, setInner] = React.useState(defaultValue ?? "")
  const [open, setOpenState] = React.useState(false)
  const [query, setQuery] = React.useState("")
  const [labelNode, setLabelNode] = React.useState<HTMLElement | null>(null)
  const [creating, setCreating] = React.useState<string | null>(null)
  const optionsRef = React.useRef<React.ReactNode>(null)
  const listId = React.useId()
  const current = value ?? inner
  const setOpen = (o: boolean) => {
    if (o && disabled) return
    if (!o) setQuery("")
    setOpenState(o)
  }
  const pick = (v: string) => {
    setOpen(false)
    if (v === current) return
    setInner(v)
    onValueChange?.(v)
  }
  const latestPick = React.useRef(pick)
  React.useEffect(() => { latestPick.current = pick })
  const pickCreated = (v: string, notListed: string) => {
    setOpen(false)
    setCreating(null)
    afterReload(() => {
      if (hasItem(optionsRef.current, v)) latestPick.current(v)
      else toast.info(notListed)
    })
  }
  return (
    <SelectContext.Provider value={{ value: current, pick, pickCreated, optionsRef, creating, setCreating, open, setOpen, disabled, query, setQuery, listId, labelNode, setLabelNode }}>
      {/* Modal, so the list scrolls when the select sits in a dialog. */}
      <PopoverPrimitive.Root modal open={open} onOpenChange={setOpen}>{children}</PopoverPrimitive.Root>
    </SelectContext.Provider>
  )
}

function SelectGroup({ children, ...props }: React.ComponentProps<typeof CommandGroup>) {
  if (React.useContext(ModeContext) === "label") return <>{children}</>
  return <CommandGroup data-slot="select-group" {...props}>{children}</CommandGroup>
}

function SelectValue({ placeholder, className, children, ...props }: React.ComponentProps<"span"> & { placeholder?: React.ReactNode }) {
  const { value, setLabelNode } = useSelect()
  if (children !== undefined) return <span data-slot="select-value" className={className} {...props}>{children}</span>
  return value
    ? <span key="value" ref={setLabelNode} data-slot="select-value" className={className} {...props} />
    : <span key="placeholder" data-slot="select-value" className={className} {...props}>{placeholder}</span>
}

function SelectTrigger({
  className,
  size = "default",
  children,
  disabled,
  onKeyDown,
  ...props
}: React.ComponentProps<"button"> & {
  size?: "sm" | "default"
}) {
  const s = useSelect()
  return (
    <PopoverPrimitive.Trigger
      type="button"
      // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- the list has a search box and actions, which a native select cannot hold
      role="combobox"
      aria-expanded={s.open}
      aria-controls={s.listId}
      data-slot="select-trigger"
      data-size={size}
      data-placeholder={s.value ? undefined : ""}
      disabled={disabled || s.disabled}
      className={cn(
        "pointer-coarse:min-h-11 flex w-fit cursor-pointer items-center justify-between gap-2 rounded-md border border-input bg-transparent px-3 py-2 text-sm whitespace-nowrap shadow-xs transition-[color,box-shadow] outline-none focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-destructive/20 data-[placeholder]:text-muted-foreground data-[size=default]:h-9 data-[size=sm]:h-8 *:data-[slot=select-value]:line-clamp-1 *:data-[slot=select-value]:flex *:data-[slot=select-value]:items-center *:data-[slot=select-value]:gap-2 dark:bg-input/30 dark:hover:bg-input/50 dark:aria-invalid:ring-destructive/40 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 [&_svg:not([class*='text-'])]:text-muted-foreground",
        className
      )}
      onKeyDown={(e) => {
        onKeyDown?.(e)
        if (e.defaultPrevented || s.open) return
        const typed = e.key.length === 1 && e.key !== " " && !e.ctrlKey && !e.metaKey && !e.altKey
        if (!typed && e.key !== "ArrowDown" && e.key !== "ArrowUp") return
        e.preventDefault()
        if (typed) s.setQuery(e.key)
        s.setOpen(true)
      }}
      {...props}
    >
      {children}
      <ChevronDownIcon aria-hidden className="size-4 opacity-50" />
    </PopoverPrimitive.Trigger>
  )
}

function countItems(node: React.ReactNode): number {
  let n = 0
  React.Children.forEach(node, (c) => {
    if (!React.isValidElement<{ children?: React.ReactNode }>(c)) return
    n += c.type === SelectItem ? 1 : countItems(c.props.children)
  })
  return n
}

function hasItem(node: React.ReactNode, value: string): boolean {
  return React.Children.toArray(node).some((c) =>
    React.isValidElement<{ value?: string; children?: React.ReactNode }>(c) && (c.type === SelectItem ? c.props.value === value : hasItem(c.props.children, value)))
}

function SelectContent({ className, children, align = "start", create }: {
  className?: string
  children?: React.ReactNode
  align?: "start" | "center" | "end"
  create?: SelectCreate
}) {
  const s = useSelect()
  const { optionsRef } = s
  React.useEffect(() => { optionsRef.current = children }, [optionsRef, children])
  return (
    <>
      <ModeContext.Provider value="label">{children}</ModeContext.Provider>
      {create?.dialog && s.creating !== null && <SelectCreateDialog create={create} name={s.creating} />}
      <PopoverContent
        data-slot="select-content"
        align={align}
        className={cn("flex w-auto max-w-(--radix-popover-content-available-width) min-w-(--radix-popover-trigger-width) flex-col p-0", className)}
        onOpenAutoFocus={(e) => {
          e.preventDefault()
          const root = e.currentTarget as HTMLElement
          root.querySelector('[cmdk-item][data-selected="true"]')?.scrollIntoView?.({ block: "nearest" })
          // Focusing the search on a phone would cover the list with the keyboard.
          const touch = window.matchMedia?.("(pointer: coarse)").matches
          const target = (!touch && root.querySelector<HTMLElement>("[cmdk-input]")) || root.querySelector<HTMLElement>("[cmdk-root]")
          target?.focus()
        }}
      >
        <SelectPanel create={create} listId={s.listId}>{children}</SelectPanel>
      </PopoverContent>
    </>
  )
}

function SelectCreateDialog({ create, name }: { create: SelectCreate; name: string }) {
  const { t } = useI18n()
  const s = useSelect()
  return <CreateDialogHost create={create} name={name} onClose={() => s.setCreating(null)} onCreated={async (id) => s.pickCreated(id, t("create.not_listed"))} />
}

function SelectPanel({ children, create, listId }: { children?: React.ReactNode; create?: SelectCreate; listId: string }) {
  const { t } = useI18n()
  const s = useSelect()
  const [inDialog] = React.useState(() => !!document.querySelector('[data-slot="dialog-content"][data-state="open"],[data-slot="sheet-content"][data-state="open"]'))
  const [adding, setAdding] = React.useState(false)
  const count = countItems(children)
  if (adding && create?.run) return <CreateNameForm label={create.label} run={create.run} name={s.query} onDone={(id) => s.pickCreated(id, t("create.not_listed"))} onCancel={() => setAdding(false)} />
  return (
    <>
      <Command filter={matchOption} defaultValue={s.value || undefined} className="min-h-0 outline-none">
        {(inDialog || create || count >= SEARCH_FROM || s.query) && (
          <CommandInput value={s.query} onValueChange={s.setQuery} placeholder={t("common.search")} aria-label={t("common.search")} />
        )}
        <CommandList id={listId} className="p-1 max-h-[min(18rem,calc(var(--radix-popover-content-available-height)-6rem))]">
          <CommandEmpty>{t(s.query ? "select.no_matches" : "select.no_options")}</CommandEmpty>
          {children}
        </CommandList>
      </Command>
      {create && (
        <div className="border-t p-1">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="w-full justify-start px-2 font-normal pointer-coarse:min-h-11"
            onClick={() => {
              if (create.run) return setAdding(true)
              s.setCreating(s.query)
              s.setOpen(false)
            }}
          >
            <PlusIcon aria-hidden />{create.label}
          </Button>
        </div>
      )}
    </>
  )
}

function SelectLabel({ className, ...props }: React.ComponentProps<"div">) {
  if (React.useContext(ModeContext) === "label") return null
  return <div data-slot="select-label" className={cn("px-2 py-1.5 text-xs text-muted-foreground", className)} {...props} />
}

function SelectItem({ className, children, value, disabled, textValue }: {
  className?: string
  children?: React.ReactNode
  value: string
  disabled?: boolean
  textValue?: string
}) {
  const s = useSelect()
  const mode = React.useContext(ModeContext)
  const selected = s.value === value
  if (mode === "label") return selected && s.labelNode ? createPortal(children, s.labelNode) : null
  return (
    <CommandItem
      data-slot="select-item"
      value={value}
      keywords={[textValue ?? textOf(children)]}
      disabled={disabled}
      aria-checked={selected}
      onSelect={() => s.pick(value)}
      className={cn("cursor-pointer pr-8 pointer-coarse:min-h-11", className)}
    >
      <span className="flex min-w-0 items-center gap-2">{children}</span>
      {selected && <CheckIcon aria-hidden className="absolute right-2 size-4" />}
    </CommandItem>
  )
}

function SelectSeparator(props: React.ComponentProps<typeof CommandSeparator>) {
  if (React.useContext(ModeContext) === "label") return null
  return <CommandSeparator data-slot="select-separator" {...props} />
}

export {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectSeparator,
  SelectTrigger,
  SelectValue,
}
