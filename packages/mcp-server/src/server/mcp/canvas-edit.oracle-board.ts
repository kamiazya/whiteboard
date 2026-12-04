/**
 * What `canvas-edit.oracle-calls.ts` and `canvas-edit.oracle-calls-groups.ts`
 * share: the two workspaces, the shape of a recorded call, and the batches
 * the calls are written as.
 */

export type Message = Record<string, unknown>

export const W = '01ARZ3NDEKTSV4RRFFQ69G5FAV'
export const C = '01ARZ3NDEKTSV4RRFFQ69G5FAW'
export const NOTHING = '01BX5ZZKBKACTAV9WEVGEMMVRZ'

export type Ids = Record<string, string>
export type Asked = [string, Message | undefined]

export const at = (ids: Ids, path: string): string => ids[path] ?? ''

/** A batch, applied, on one of the boards `ids` names. */
export const on =
  (ids: Ids, path: string) =>
  (ops: Message[], more: Message = {}): Message => ({
    workspaceId: W,
    documentId: at(ids, path),
    mode: 'apply',
    ops,
    ...more,
  })

/** A batch, applied, on the crowd's board. */
export const crowdOf =
  (crowded: Ids) =>
  (ops: Message[]): Message => ({
    workspaceId: C,
    documentId: at(crowded, 'crowded'),
    mode: 'apply',
    ops,
  })
