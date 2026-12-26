/// A copy of [schema] in which everything under a node marked secret (`x-sensitive` or `writeOnly`) is marked secret
/// itself.
///
/// guatiao_flutter's forms at the pinned commit obscure a field only by its own mark: an object, list or map marked
/// as a whole would have its fields drawn as plain text boxes. Every form the app builds from a served schema goes
/// through this first. A `$ref` is not followed: the served settings come with theirs inlined.
Map<String, Object?> secretsOnFields(Map<Object?, Object?> schema) =>
    _marked(schema, false) as Map<String, Object?>;

/// Whether [node] is marked secret on itself.
bool markedSecret(Object? node) =>
    node is Map && (node['x-sensitive'] == true || node['writeOnly'] == true);

/// The schema keywords whose values are schemas or lists or maps of them.
const _schemaKeys = {
  'items',
  'additionalProperties',
  'not',
  'if',
  'then',
  'else',
  'contains',
};
const _schemaLists = {'oneOf', 'anyOf', 'allOf', 'prefixItems'};
const _schemaMaps = {
  'properties',
  'patternProperties',
  r'$defs',
  'definitions',
};

Object? _marked(Object? node, bool under) {
  if (node is! Map) return node;
  final secret = under || markedSecret(node);
  final out = <String, Object?>{};
  for (final MapEntry(:key, :value) in node.entries) {
    final name = '$key';
    out[name] = switch (name) {
      _ when _schemaKeys.contains(name) => _marked(value, secret),
      _ when _schemaLists.contains(name) && value is List => [
        for (final each in value) _marked(each, secret),
      ],
      _ when _schemaMaps.contains(name) && value is Map => {
        for (final MapEntry(:key, :value) in value.entries)
          '$key': _marked(value, secret),
      },
      _ => value,
    };
  }
  if (secret) out['x-sensitive'] = true;
  return out;
}
