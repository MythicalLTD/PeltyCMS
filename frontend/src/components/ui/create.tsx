import * as React from "react"
import { PlusIcon } from "@phosphor-icons/react"
import { toast } from "sonner"

import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover"
import { ApiError } from "@/lib/api"
import { useI18n } from "@/lib/i18n"

/** Handed to a full form that was opened from a picker. `name` is what the user had typed in its search. */
export interface CreateDialogProps {
  name: string
  /** Call once saved. Resolves when the picker's list has reloaded. */
  onCreated: (id: string, record?: unknown) => Promise<void>
  onClose: () => void
}

/** Lets a picker add a missing item: `run` needs only a name, `dialog` opens the item's full form. */
export type SelectCreate = { label: string } & (
  | { run: (name: string) => Promise<string>; dialog?: undefined }
  | { dialog: (props: CreateDialogProps) => React.ReactNode; run?: undefined }
)

export function CreateDialogHost({ create, ...props }: CreateDialogProps & { create: SelectCreate }) {
  if (!create.dialog) return null
  return (
    // React events cross portals: without this, saving the new item would also submit the form behind it.
    <div className="contents" onSubmit={(e) => e.stopPropagation()}>
      <React.Suspense fallback={null}>{create.dialog(props)}</React.Suspense>
    </div>
  )
}

/** Not a <form>: it can sit inside the dialog's own form, whose submit it must not trigger. */
export function CreateNameForm({ label, run, name: initial, onDone, onCancel }: {
  label: string
  run: (name: string) => Promise<string>
  name: string
  onDone: (id: string) => void
  onCancel: () => void
}) {
  const { t, tCode } = useI18n()
  const id = React.useId()
  const input = React.useRef<HTMLInputElement>(null)
  const [name, setName] = React.useState(initial)
  const [busy, setBusy] = React.useState(false)
  const [error, setError] = React.useState<string | null>(null)
  React.useEffect(() => input.current?.focus(), [])
  const submit = async () => {
    if (busy || !name.trim()) return
    setBusy(true)
    setError(null)
    try {
      onDone(await run(name.trim()))
    } catch (e) {
      setError(e instanceof ApiError ? tCode(e.code) : t("error.internal"))
      setBusy(false)
    }
  }
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key !== "Enter" && !(e.key.toLowerCase() === "s" && (e.ctrlKey || e.metaKey))) return
    e.preventDefault()
    e.stopPropagation()
    void submit()
  }
  return (
    <div className="grid w-64 max-w-full min-w-full gap-3 p-3">
      <div className="grid gap-2">
        <Label htmlFor={id}>{label}</Label>
        <Input ref={input} onKeyDown={onKeyDown} id={id} maxLength={80} placeholder={t("create.name")} value={name} aria-invalid={!!error} aria-describedby={error ? `${id}-error` : undefined} onChange={(e) => setName(e.target.value)} />
        {error && <p id={`${id}-error`} role="alert" className="text-sm text-destructive">{error}</p>}
      </div>
      <div className="flex justify-end gap-2">
        <Button type="button" size="sm" variant="outline" className="pointer-coarse:min-h-11" onClick={onCancel}>{t("action.cancel")}</Button>
        <Button type="button" size="sm" className="pointer-coarse:min-h-11" disabled={busy || !name.trim()} onClick={() => void submit()}>{t("create.submit")}</Button>
      </div>
    </div>
  )
}

/** "New …" button for checkbox lists. `ids` are the rows on show; a new item that is not among them is not ticked. */
export function CreateButton({ create, ids, onCreated }: { create?: SelectCreate; ids: string[]; onCreated: (id: string) => void }) {
  const { t } = useI18n()
  const [open, setOpen] = React.useState(false)
  const finish = (id: string) => {
    if (ids.includes(id)) onCreated(id)
    else toast.info(t("create.not_listed"))
  }
  const latest = React.useRef(finish)
  React.useEffect(() => { latest.current = finish })
  if (!create) return null
  const done = (id: string) => {
    setOpen(false)
    afterReload(() => latest.current(id))
  }
  const button = (
    <Button type="button" variant="outline" size="sm" className="justify-self-start self-start pointer-coarse:min-h-11" onClick={create.run ? undefined : () => setOpen(true)}>
      <PlusIcon aria-hidden />{create.label}
    </Button>
  )
  if (create.run) {
    return (
      <Popover modal open={open} onOpenChange={setOpen}>
        <PopoverTrigger asChild>{button}</PopoverTrigger>
        <PopoverContent align="start" className="w-auto p-0"><CreateNameForm label={create.label} run={create.run} name="" onDone={done} onCancel={() => setOpen(false)} /></PopoverContent>
      </Popover>
    )
  }
  return (
    <>
      {button}
      {open && <CreateDialogHost create={create} name="" onClose={() => setOpen(false)} onCreated={async (id) => done(id)} />}
    </>
  )
}

/** Query results reach components on the next timer tick, so a picker waits for it before it looks for the new item. */
export function afterReload(fn: () => void) {
  setTimeout(fn)
}
