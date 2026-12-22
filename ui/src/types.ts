export * from './protocol'
export type Id = string
/// What a connection of yours made: the event of it.
export type MadeOf = Extract<import('./protocol').Event, { type: 'made' }>['data']
