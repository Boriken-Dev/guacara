import 'machine.g.dart';
import 'serving.g.dart';
import 'instance_row.g.dart';
import 'item.g.dart';
import 'places.g.dart';
import 'providers.g.dart';
import 'routes.g.dart';

export 'acting.g.dart';
export 'config.g.dart';
export 'generating.g.dart';
export 'instance_form.g.dart';
export 'instance_row.g.dart';
export 'item.g.dart';
export 'places.g.dart' show PlacesPlacesItem;
export 'providers.g.dart'
    show ProvidersProvidersItem, ProvidersProvidersItemMachine;
export 'routes.g.dart' show Routes, RoutesKindsItem, RoutesRoutesItem;
export 'saving_instance.g.dart';
export 'saving_route.g.dart';
export 'writing.g.dart';

/// A provider of instances, with the schema of its settings.
typedef ProviderRow = ProvidersProvidersItem;

/// The settings of a type of vault that a paired machine fills in, by their names.
typedef ProviderRowMachine = ProvidersProvidersItemMachine;

/// What a way to the network can be, with the schema of its settings.
typedef RouteKind = RoutesKindsItem;

/// A way to the network the person set up.
typedef RouteRow = RoutesRoutesItem;

/// One place of a vault (a folder, a collection): its text, which a listing and a write take back, and its segments.
typedef PlaceRow = PlacesPlacesItem;

/// Where an item sits: the place's text and segments.
typedef ItemPlace = ItemPlacesItem;

/// A place as a person reads and writes it: its segments with `/` between, a `/` or `\` in one written with a `\` before it.
String placeText(List<String> segments) => segments
    .map((name) => name.replaceAll('\\', '\\\\').replaceAll('/', '\\/'))
    .join('/');

/// Whether two lists of segments name the same place.
bool samePlace(List<String> a, List<String> b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

/// Whether [inner] is [outer] or beneath it.
bool withinPlace(List<String> inner, List<String> outer) =>
    inner.length >= outer.length &&
    samePlace(inner.sublist(0, outer.length), outer);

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

/// The places of an instance, parents before what they hold.
class PlacesAnswer extends Answer {
  const PlacesAnswer(
    super.outcome, {
    super.why,
    super.needsPerson,
    this.places = const [],
  });

  final List<PlaceRow> places;
}

/// Whether an instance was saved or removed.
class InstanceSaved extends Answer {
  const InstanceSaved(super.outcome, {super.why});
}

/// What is granted: one item of a vault, or all of it where [item] is null.
typedef Grant = ({String vault, String? item});

/// What a machine or a program may do with [grant] that no level includes.
typedef Beyond = ({
  Grant grant,
  bool sessions,
  bool places,
  bool options,
  bool leases,
});

/// What a machine or a program may do with what sits in one folder of a vault, whatever it may do with the rest.
typedef FolderMay = ({String vault, List<String> folder, MachineAccess access});

/// This machine as others know it, and the ones paired with it.
class KnownMachines {
  const KnownMachines({
    this.name,
    this.id,
    this.listen,
    this.announces = false,
    this.notAnnounced,
    this.machines = const [],
    this.serving = const Serving(),
  });

  final String? name;

  /// Its id; null until its key was made, by pairing or by listening.
  final String? id;

  /// Where it listens when it lets machines in; null until that was chosen.
  final String? listen;

  /// Whether the local network is told of it, and why it is not although it should be.
  final bool announces;
  final String? notAnnounced;
  final List<Machine> machines;

  /// What else is said about letting machines in.
  final Serving serving;
}
