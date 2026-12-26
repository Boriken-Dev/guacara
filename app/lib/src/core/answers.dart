import 'instance_row.g.dart';
import 'item.g.dart';
import 'providers.g.dart';

export 'acting.g.dart';
export 'config.g.dart';
export 'generating.g.dart';
export 'instance_form.g.dart';
export 'instance_row.g.dart';
export 'item.g.dart';
export 'providers.g.dart' show ProvidersProvidersItem;
export 'saving_instance.g.dart';
export 'writing.g.dart';

/// A provider of instances, with the schema of its settings.
typedef ProviderRow = ProvidersProvidersItem;

/// What became of a call, as the library words it.
enum Outcome {
  done,
  missing,
  locked,
  unavailable,
  unreachable,
  waiting,
  refused,
  conflict,
  needsInput,
  ambiguous,
  unknown;

  static Outcome of(String wire) => switch (wire) {
    'done' => done,
    'missing' => missing,
    'locked' => locked,
    'unavailable' => unavailable,
    'unreachable' => unreachable,
    'waiting' => waiting,
    'refused' => refused,
    'conflict' => conflict,
    'needs_input' => needsInput,
    'ambiguous' => ambiguous,
    _ => unknown,
  };
}

/// The outcome of a call and why, for a person.
class Answer {
  const Answer(this.outcome, {this.why, this.needsPerson = false});

  final Outcome outcome;
  final String? why;

  /// It could be done with somebody at the keyboard (an unlock first).
  final bool needsPerson;

  bool get done => outcome == Outcome.done;
}

/// The items of an instance. Never a value.
class Listed extends Answer {
  const Listed(
    super.outcome, {
    super.why,
    super.needsPerson,
    this.items = const [],
    this.more = false,
  });

  final List<Item> items;

  /// More items than one listing takes.
  final bool more;
}

/// One item and the values of its public fields.
class Shown extends Answer {
  const Shown(
    super.outcome, {
    super.why,
    super.needsPerson,
    this.item,
    this.public = const {},
  });

  final Item? item;

  /// Public field values by field name.
  final Map<String, String> public;
}

/// What an unlock answered.
class UnlockAnswer extends Answer {
  const UnlockAnswer(super.outcome, {super.why, this.form, this.row});

  /// The schema of what the provider asks for next.
  final Object? form;

  /// The instance as it stands after it.
  final InstanceRow? row;
}

/// One value, read at the moment it is shown or copied. Held only as long as that.
class Revealed extends Answer {
  const Revealed(
    super.outcome, {
    super.why,
    super.needsPerson,
    this.value,
    this.kind,
    this.encoding,
    this.expiresIn,
  });

  final String? value;
  final String? kind;
  final String? encoding;

  /// Seconds the value stays good, where it changes (a one-time code).
  final int? expiresIn;

  @override
  String toString() => 'Revealed($outcome, value: [sensitive])';
}

/// What a write or a removal answered.
class Wrote extends Answer {
  const Wrote(
    super.outcome, {
    super.why,
    super.needsPerson,
    this.item,
    this.revision,
  });

  /// The item's id.
  final String? item;
  final String? revision;
}

/// What an action answered.
class Acted extends Answer {
  const Acted(
    super.outcome, {
    super.why,
    super.needsPerson,
    this.item,
    this.form,
    this.leased = false,
    this.leaseEndsIn,
  });

  final Item? item;

  /// The schema of what the action asks for next.
  final Object? form;

  /// The app holds a lease on the item.
  final bool leased;
  final int? leaseEndsIn;
}

/// Whether an instance was saved or removed.
class InstanceSaved extends Answer {
  const InstanceSaved(super.outcome, {super.why});
}
