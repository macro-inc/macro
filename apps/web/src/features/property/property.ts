// Composable property component namespace.
//
// Mirrors @entity: small extractors compose under <Property.Root> to render
// property values in any layout, replacing the duplicated PropertyValue /
// CondensedPropertyValue / InlinePropertyValue / ListPropertyValue trees.
//
// A module namespace holds live bindings, so a module importing this one in
// the middle of the editors' import cycle reads no editor before it exists.

export * as Property from './property-components';
