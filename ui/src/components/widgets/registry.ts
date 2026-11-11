import type { ValueTileField } from './fields'

export type WidgetType =
  | 'valueTile'
  | 'telemetry'
  | 'telemetryList'
  | 'link'
  | 'security'
  | 'statusText'
  | 'connection'
  | 'camera'
  | 'pfd'

export type { ValueTileField } from './fields'
export { VALUE_TILE_FIELDS } from './fields'

export interface WidgetCatalogItem {
  type: WidgetType
  nameKey: string
  descKey: string
  defaultWidth: number
  defaultHeight: number
  minWidth: number
  minHeight: number
  multiple: boolean
  defaultField?: ValueTileField
}

export const WIDGET_CATALOG: Record<WidgetType, WidgetCatalogItem> = {
  valueTile: {
    type: 'valueTile',
    nameKey: 'widgets.catalog.valueTile.name',
    descKey: 'widgets.catalog.valueTile.desc',
    defaultWidth: 160,
    defaultHeight: 88,
    minWidth: 120,
    minHeight: 72,
    multiple: true,
    defaultField: 'altRelM',
  },
  telemetry: {
    type: 'telemetry',
    nameKey: 'widgets.catalog.telemetry.name',
    descKey: 'widgets.catalog.telemetry.desc',
    defaultWidth: 360,
    defaultHeight: 340,
    minWidth: 280,
    minHeight: 200,
    multiple: false,
  },
  telemetryList: {
    type: 'telemetryList',
    nameKey: 'widgets.catalog.telemetryList.name',
    descKey: 'widgets.catalog.telemetryList.desc',
    defaultWidth: 320,
    defaultHeight: 240,
    minWidth: 260,
    minHeight: 160,
    multiple: false,
  },
  link: {
    type: 'link',
    nameKey: 'widgets.catalog.link.name',
    descKey: 'widgets.catalog.link.desc',
    defaultWidth: 360,
    defaultHeight: 320,
    minWidth: 280,
    minHeight: 200,
    multiple: false,
  },
  security: {
    type: 'security',
    nameKey: 'widgets.catalog.security.name',
    descKey: 'widgets.catalog.security.desc',
    defaultWidth: 360,
    defaultHeight: 260,
    minWidth: 260,
    minHeight: 160,
    multiple: false,
  },
  statusText: {
    type: 'statusText',
    nameKey: 'widgets.catalog.statusText.name',
    descKey: 'widgets.catalog.statusText.desc',
    defaultWidth: 360,
    defaultHeight: 220,
    minWidth: 260,
    minHeight: 140,
    multiple: false,
  },
  connection: {
    type: 'connection',
    nameKey: 'widgets.catalog.connection.name',
    descKey: 'widgets.catalog.connection.desc',
    defaultWidth: 360,
    defaultHeight: 340,
    minWidth: 280,
    minHeight: 240,
    multiple: false,
  },
  camera: {
    type: 'camera',
    nameKey: 'widgets.catalog.camera.name',
    descKey: 'widgets.catalog.camera.desc',
    defaultWidth: 480,
    defaultHeight: 270,
    minWidth: 240,
    minHeight: 135,
    multiple: true,
  },
  pfd: {
    type: 'pfd',
    nameKey: 'widgets.catalog.pfd.name',
    descKey: 'widgets.catalog.pfd.desc',
    defaultWidth: 360,
    defaultHeight: 260,
    minWidth: 280,
    minHeight: 180,
    multiple: false,
  },
}
