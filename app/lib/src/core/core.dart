import 'dart:async';
import 'dart:isolate';

import 'package:guatiao/ffi.dart' show bundledLibraryPath;
import 'package:guatiao/guatiao.dart'
    show GuatiaoException, Instance, Registry, Value;

import 'acted.g.dart' as w;
import 'answers.dart';
import 'app_settings.g.dart';
import 'browsers.g.dart';
import 'generated.g.dart';
import 'instances.g.dart';
import 'items.g.dart';
import 'kinds.g.dart';
import 'listing.g.dart';
import 'looked.g.dart';
import 'places.g.dart';
import 'providers.g.dart';
import 'removing.g.dart';
import 'revealed.g.dart' as w;
import 'saved.g.dart' as w;
import 'unlocked.g.dart';
import 'unlocking.g.dart' as w;
import 'written.g.dart';

export 'answers.dart';
export 'browsers.g.dart';

/// What the app asks of the library. Every answer is data: a locked instance, a refusal and a missing item are
/// outcomes, and a call throws [CoreFailure] only when the library could not answer at all.
abstract interface class Core {
  /// Where the configuration is, what went wrong reading it, and what could not be loaded.
  Future<Config> config();

  /// What instances can be made of, each with the schema of its settings.
  Future<List<ProviderRow>> providers();

  /// The configured instances and their locks.
  Future<List<InstanceRow>> instances();

  /// One instance as it stands now.
  Future<InstanceRow> state(String instance);

  /// Unlocks [instance] with a password, the input a form asked for, or neither: then the system is asked to show
  /// its own window, and the answer is [Outcome.waiting].
  Future<UnlockAnswer> unlock(String instance, {String? secret, Object? input});

  /// Locks [instance].
  Future<InstanceRow> lock(String instance);

  /// Every item of [instance]. Never a value.
  Future<Listed> list(String instance);

  /// Every place of [instance] (folders, collections), parents before what they hold.
  Future<PlacesAnswer> places(String instance);

  /// One item by its reference, with the values of its public fields.
  Future<Shown> look(String reference);

  /// One field's value, by a reference that names it.
  Future<Revealed> readField(String reference);

  /// Makes or changes an item.
  Future<Wrote> write(String instance, Writing request);

  /// Removes an item by its reference.
  Future<Wrote> remove(String reference, {String? expect});

  /// Runs an action of an item or of the instance.
  Future<Acted> act(String instance, Acting request);

  /// A password made by the library.
  Future<String> generate(Generating request);

  /// An instance's settings, each secret replaced by the placeholder it names.
  Future<InstanceForm> instanceSettings(String name);

  /// Keeps an instance's settings and writes the configuration file.
  Future<InstanceSaved> saveInstance(SavingInstance request);

  /// Takes an instance out, and out of the configuration file.
  Future<InstanceSaved> removeInstance(String name);

  /// The browser link as it stands: whether it is on, the paired browsers, what waits for the person. Answered at
  /// once, so it is asked again and again.
  Future<Browsers> browsers();

  /// Turns the browser link on or off. It is off when the library starts.
  Future<Browsers> serveBrowsers(bool on);

  /// Gives the person's answer to a question of [browsers]; nothing for one that no longer waits.
  Future<Browsers> answerBrowser(int question, bool yes);

  /// Forgets a paired browser.
  Future<Browsers> forgetBrowser(String peer);

  /// Ends the library. Nothing is asked of it afterwards.
  Future<void> close();
}

/// The library could not answer: its words, which never hold a value.
class CoreFailure implements Exception {
  const CoreFailure(this.message);

  final String message;

  @override
  String toString() => message;
}

/// The library in the app's own native file, owned by one isolate of its own: every call blocks there, and the
/// window never waits for a server.
class NativeCore implements Core {
  NativeCore._();

  /// Opens the configuration file at [config], else the person's own. Browsers reach it at [link] (`pipe:NAME`,
  /// `unix:PATH`), else at the person's own place.
  static Future<NativeCore> start({String? config, String? link}) async {
    final core = NativeCore._();
    await core._begin(AppSettings(config: config, link: link));
    return core;
  }

  final _told = ReceivePort();
  final _waiting = <int, Completer<Object?>>{};
  final _over = Completer<void>();
  late final SendPort _worker;
  var _next = 0;

  Future<void> _begin(AppSettings settings) async {
    final ready = Completer<SendPort>();
    _told.listen((message) {
      switch (message) {
        case final SendPort port:
          ready.complete(port);
        case _Reply(:final id, :final plain):
          _waiting.remove(id)?.complete(plain);
        case _Failed(:final id, :final message):
          _waiting.remove(id)?.completeError(CoreFailure(message));
        // The isolate ended.
        case null:
          if (!_over.isCompleted) _over.complete();
          _fail('the library has stopped');
        // An isolate that fails says so in a list of texts, and ends.
        case [final String error, final String? _]:
          if (!ready.isCompleted) ready.completeError(CoreFailure(error));
          _fail(error);
      }
    });
    await Isolate.spawn(
      _serve,
      (settings.toDart(), _told.sendPort),
      debugName: 'library',
      onError: _told.sendPort,
      onExit: _told.sendPort,
    );
    _worker = await ready.future;
  }

  void _fail(String why) {
    for (final waits in _waiting.values) {
      waits.completeError(CoreFailure(why));
    }
    _waiting.clear();
  }

  Future<Object?> _ask(String slot, [List<Object?> args = const []]) {
    if (_over.isCompleted) {
      return Future.error(const CoreFailure('the library has stopped'));
    }
    final id = _next++;
    final answer = _waiting[id] = Completer<Object?>();
    _worker.send(_Call(id, slot, args));
    return answer.future;
  }

  @override
  Future<Config> config() async => Config.fromDart(await _ask('config'));

  @override
  Future<List<ProviderRow>> providers() async =>
      Providers.fromDart(await _ask('providers')).providers;

  @override
  Future<List<InstanceRow>> instances() async => [
    for (final row in Instances.fromDart(await _ask('instances')).instances)
      InstanceRow.fromDart(row.toDart()),
  ];

  @override
  Future<InstanceRow> state(String instance) async =>
      InstanceRow.fromDart(await _ask('state', [instance]));

  @override
  Future<UnlockAnswer> unlock(
    String instance, {
    String? secret,
    Object? input,
  }) async {
    final request = w.Unlocking(secret: secret, input: input).toDart();
    final answer = Unlocked.fromDart(await _ask('unlock', [instance, request]));
    return UnlockAnswer(
      Outcome.of(answer.outcome.wire),
      why: answer.why,
      form: answer.form,
      row: switch (answer.instance) {
        final row? => InstanceRow.fromDart(row.toDart()),
        null => null,
      },
    );
  }

  @override
  Future<InstanceRow> lock(String instance) async =>
      InstanceRow.fromDart(await _ask('lock', [instance]));

  @override
  Future<Listed> list(String instance) async {
    final answer = Items.fromDart(
      await _ask('list', [instance, const Listing().toDart()]),
    );
    return Listed(
      Outcome.of(answer.outcome.wire),
      why: answer.why,
      needsPerson: answer.needsPerson ?? false,
      items: [
        for (final item in answer.items ?? const <ItemsItemsItem>[])
          Item.fromDart(item.toDart()),
      ],
      more: answer.more ?? false,
    );
  }

  @override
  Future<PlacesAnswer> places(String instance) async {
    final answer = Places.fromDart(await _ask('places', [instance]));
    return PlacesAnswer(
      Outcome.of(answer.outcome.wire),
      why: answer.why,
      needsPerson: answer.needsPerson ?? false,
      places: answer.places ?? const [],
    );
  }

  @override
  Future<Shown> look(String reference) async {
    final answer = Looked.fromDart(await _ask('look', [reference]));
    return Shown(
      Outcome.of(answer.outcome.wire),
      why: answer.why,
      needsPerson: answer.needsPerson ?? false,
      item: switch (answer.item) {
        final item? => Item.fromDart(item.toDart()),
        null => null,
      },
      public: {
        for (final field in answer.public ?? const <LookedPublicItem>[])
          field.name: field.value,
      },
    );
  }

  @override
  Future<Revealed> readField(String reference) async {
    final answer = w.Revealed.fromDart(await _ask('read_field', [reference]));
    return Revealed(
      Outcome.of(answer.outcome.wire),
      why: answer.why,
      needsPerson: answer.needsPerson ?? false,
      value: answer.value,
      kind: answer.kind,
      encoding: answer.encoding,
      expiresIn: answer.expiresIn,
    );
  }

  @override
  Future<Wrote> write(String instance, Writing request) async {
    final answer = Written.fromDart(
      await _ask('write', [instance, request.toDart()]),
    );
    return _wrote(answer);
  }

  @override
  Future<Wrote> remove(String reference, {String? expect}) async {
    final answer = Written.fromDart(
      await _ask('remove', [reference, Removing(expect: expect).toDart()]),
    );
    return _wrote(answer);
  }

  static Wrote _wrote(Written answer) => Wrote(
    Outcome.of(answer.outcome.wire),
    why: answer.why,
    needsPerson: answer.needsPerson ?? false,
    item: answer.item,
    revision: answer.revision,
  );

  @override
  Future<Acted> act(String instance, Acting request) async {
    final answer = w.Acted.fromDart(
      await _ask('act', [instance, request.toDart()]),
    );
    return Acted(
      Outcome.of(answer.outcome.wire),
      why: answer.why,
      needsPerson: answer.needsPerson ?? false,
      item: switch (answer.item) {
        final item? => Item.fromDart(item.toDart()),
        null => null,
      },
      form: answer.form,
      leased: answer.leased ?? false,
      leaseEndsIn: answer.leaseEndsIn,
    );
  }

  @override
  Future<String> generate(Generating request) async =>
      Generated.fromDart(await _ask('generate', [request.toDart()])).value;

  @override
  Future<InstanceForm> instanceSettings(String name) async =>
      InstanceForm.fromDart(await _ask('instance_settings', [name]));

  @override
  Future<InstanceSaved> saveInstance(SavingInstance request) async {
    final answer = w.Saved.fromDart(
      await _ask('save_instance', [request.toDart()]),
    );
    return InstanceSaved(Outcome.of(answer.outcome.wire), why: answer.why);
  }

  @override
  Future<InstanceSaved> removeInstance(String name) async {
    final answer = w.Saved.fromDart(await _ask('remove_instance', [name]));
    return InstanceSaved(Outcome.of(answer.outcome.wire), why: answer.why);
  }

  @override
  Future<Browsers> browsers() async =>
      Browsers.fromDart(await _ask('browsers'));

  @override
  Future<Browsers> serveBrowsers(bool on) async =>
      Browsers.fromDart(await _ask('serve_browsers', [on]));

  @override
  Future<Browsers> answerBrowser(int question, bool yes) async =>
      Browsers.fromDart(await _ask('answer_browser', [question, yes]));

  @override
  Future<Browsers> forgetBrowser(String peer) async =>
      Browsers.fromDart(await _ask('forget_browser', [peer]));

  @override
  Future<void> close() async {
    if (!_over.isCompleted) {
      _worker.send(null);
      await _over.future;
    }
    _told.close();
  }
}

class _Call {
  const _Call(this.id, this.slot, this.args);
  final int id;
  final String slot;
  final List<Object?> args;
}

class _Reply {
  const _Reply(this.id, this.plain);
  final int id;
  final Object? plain;
}

class _Failed {
  const _Failed(this.id, this.message);
  final int id;
  final String message;
}

/// The isolate that owns the library: a registry over the app's native file, one instance of the app's provider,
/// and every call made on it, one after the other. A value answered is copied out as plain Dart and its native
/// copy closed at once (wiped, for a sensitive slot).
Future<void> _serve((Object?, SendPort) given) async {
  final (settings, tell) = given;
  final file = bundledLibraryPath('guatiao');
  if (file == null) {
    throw StateError('the app was built without its native file');
  }
  final registry = Registry('guacara', '0')..loadFile(file);
  final Instance instance;
  try {
    final key = registry.best(GuacaraApp.kind.name)['key']! as String;
    instance = registry.create(key, settings);
  } on GuatiaoException catch (error) {
    registry.close();
    throw StateError('the library could not be opened: ${error.message}');
  }
  final app = instance.bind(GuacaraApp.kind);
  final asked = ReceivePort();
  tell.send(asked.sendPort);
  await for (final message in asked) {
    if (message is! _Call) break;
    try {
      final value = _call(app, message.slot, message.args);
      try {
        tell.send(_Reply(message.id, value.toDart()));
      } finally {
        value.close();
      }
    } on GuatiaoException catch (error) {
      tell.send(
        _Failed(
          message.id,
          error.message.isEmpty ? 'the library refused' : error.message,
        ),
      );
    }
  }
  asked.close();
  app.destroy();
  instance.close();
  registry.close();
}

Value _call(GuacaraAppRemote app, String slot, List<Object?> a) =>
    switch (slot) {
      'config' => app.config(),
      'providers' => app.providers(),
      'instances' => app.instances(),
      'state' => app.state(a[0]! as String),
      'unlock' => app.unlock(a[0]! as String, a[1]),
      'lock' => app.lock(a[0]! as String),
      'list' => app.list(a[0]! as String, a[1]),
      'places' => app.places(a[0]! as String),
      'look' => app.look(a[0]! as String),
      'read_field' => app.readField(a[0]! as String),
      'write' => app.write(a[0]! as String, a[1]),
      'remove' => app.remove(a[0]! as String, a[1]),
      'act' => app.act(a[0]! as String, a[1]),
      'generate' => app.generate(a[0]),
      'instance_settings' => app.instanceSettings(a[0]! as String),
      'save_instance' => app.saveInstance(a[0]),
      'remove_instance' => app.removeInstance(a[0]! as String),
      'browsers' => app.browsers(),
      'serve_browsers' => app.serveBrowsers(a[0]! as bool),
      'answer_browser' => app.answerBrowser(a[0]! as int, a[1]! as bool),
      'forget_browser' => app.forgetBrowser(a[0]! as String),
      _ => throw ArgumentError.value(slot, 'slot'),
    };
