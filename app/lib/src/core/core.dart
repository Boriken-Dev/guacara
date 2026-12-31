import 'dart:async';
import 'dart:ffi' show Pointer;
import 'dart:isolate';

import 'package:guatiao/ffi.dart' show bundledLibraryPath;
import 'package:guatiao/guatiao.dart'
    show GuatiaoException, Instance, Registry, Value;

import 'acted.g.dart' as w;
import 'agents.g.dart';
import 'answers.dart';
import 'app_settings.g.dart';
import 'browser_setup.g.dart';
import 'browsers.g.dart';
import 'generated.g.dart';
import 'instances.g.dart';
import 'items.g.dart';
import 'kinds.g.dart';
import 'key_made.g.dart';
import 'listing.g.dart';
import 'looked.g.dart';
import 'machine.g.dart';
import 'machines.g.dart';
import 'nearby.g.dart';
import 'pairing.g.dart';
import 'pairing_request.g.dart';
import 'program.g.dart';
import 'programs.g.dart';
import 'places.g.dart';
import 'providers.g.dart';
import 'removing.g.dart';
import 'revealed.g.dart' as w;
import 'saved.g.dart' as w;
import 'serving.g.dart';
import 'sharing.g.dart';
import 'ssh_keys.g.dart';
import 'unlocked.g.dart';
import 'unlocking.g.dart' as w;
import 'ways.g.dart';
import 'web.g.dart';
import 'written.g.dart';

export 'agents.g.dart';
export 'answers.dart';
export 'browser_setup.g.dart';
export 'browsers.g.dart';
export 'key_made.g.dart';
export 'machine.g.dart';
export 'nearby.g.dart';
export 'pairing.g.dart';
export 'pairing_request.g.dart';
export 'program.g.dart';
export 'serving.g.dart';
export 'sharing.g.dart';
export 'ssh_keys.g.dart';
export 'ways.g.dart';
export 'web.g.dart';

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

  /// The ways to the network a vault can take.
  Future<Routes> routes();

  /// Keeps one and writes the configuration file.
  Future<InstanceSaved> saveRoute(SavingRoute request);

  /// Takes one out; refused while a vault takes it.
  Future<InstanceSaved> removeRoute(String name);

  /// The browser link as it stands: whether it is on, the paired browsers, what waits for the person. Answered at
  /// once, so it is asked again and again.
  Future<Browsers> browsers();

  /// Turns the browser link on or off. It is off when the library starts.
  Future<Browsers> serveBrowsers(bool on);

  /// Gives the person's answer to a question of [browsers]; nothing for one that no longer waits.
  Future<Browsers> answerBrowser(int question, bool yes);

  /// Saves as the person chose for a save question: the index of a vault, or of an update counted after the vaults.
  Future<Browsers> answerBrowserSave(int question, int choice);

  /// Forgets a paired browser.
  Future<Browsers> forgetBrowser(String peer);

  /// Which program each browser of this user starts for the extension.
  Future<BrowserSetup> browserSetup();

  /// Has the browsers of this user start the command this app came with, or, turned off, start none.
  Future<BrowserSetup> setUpBrowsers(bool on);

  /// What this app lets others use: whether programs may use its SSH keys and paired machines may ask, and the
  /// request that waits for the person. Answered at once, so it is asked again and again.
  Future<Sharing> sharing();

  /// Gives the person's answer to the request [sharing] shows; nothing for any other.
  Future<Sharing> answerRequest(int request, bool yes);

  /// Refuses that request and every one that waits from the same machine or program.
  Future<Sharing> refuseRequests(int request);

  /// Lets the program whose request [sharing] shows do what [access] says, and asks the person each time where [ask]
  /// says so.
  Future<Sharing> allowProgram(int request, MachineAccess access, bool ask);

  /// Turns the SSH agent on or off, now and when the app next starts. On again tries again.
  Future<InstanceSaved> serveKeys(bool on);

  /// The SSH keys programs of this computer may use.
  Future<List<SshKeysKeysItem>> sshKeys();
  Future<InstanceSaved> saveSshKeys(List<SshKeysKeysItem> keys);

  /// Lets paired machines in at [listen] (`HOST:PORT`; empty for the address kept), or no longer.
  Future<InstanceSaved> serveMachines(bool on, [String listen = '']);

  /// This machine, and the ones paired with it.
  Future<KnownMachines> machines();

  /// Tells the local network of this machine while it lets machines in, or no longer.
  Future<InstanceSaved> announceMachines(bool on);

  /// Keeps what else is said about letting machines in, and listens again by it.
  Future<InstanceSaved> saveServing(Serving serving);

  /// The vaults that more than one way leads to, each with its ways, the first the one to show it by.
  Future<List<WaysSameItem>> ways();

  /// The machines on the local network that say they share vaults: those heard since the first call. It listens until it is
  /// asked with false.
  Future<Nearby> near(bool listen);

  /// Changes what a paired machine may use, by its name.
  Future<InstanceSaved> saveMachine(Machine machine);

  /// Forgets a paired machine.
  Future<InstanceSaved> removeMachine(String name);

  /// Lets other programs of this user ask, now and when the app next starts, or no longer. On again tries again.
  Future<InstanceSaved> servePrograms(bool on);

  /// The programs that asked, each with what it may use.
  Future<List<Program>> programs();

  /// Changes what a program may use, by its name.
  Future<InstanceSaved> saveProgram(Program program);

  /// Forgets a program: the person is asked about it when it next asks.
  Future<InstanceSaved> removeProgram(String name);

  /// How scripts and agents ask over HTTP.
  Future<Web> web();

  /// Keeps [web] and answers there, now and when the app next starts, or no longer. On again tries again.
  Future<InstanceSaved> serveWeb(Web web);

  /// Makes a key for a script to be called [name], told this once. It is one of [programs] from then on.
  Future<KeyMade> addKey(String name, MachineAccess access, bool ask);

  /// Begins to pair with a machine, at once: [pairing] says how it goes on.
  Future<Pairing> pairMachine(PairingRequest request);

  /// The pairing that runs. Answered at once.
  Future<Pairing> pairing();
  Future<Pairing> stopPairing();

  /// What an agent (an assistant that uses tools) may do.
  Future<Agents> agents();
  Future<InstanceSaved> saveAgents(Agents agents);

  /// Loads the provider library at [path] and keeps it, or takes it out.
  Future<InstanceSaved> addLibrary(String path);
  Future<InstanceSaved> removeLibrary(String path);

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

/// Calls to an isolate that serves the library, answered one after the other.
class _Lane {
  final _told = ReceivePort();
  final _waiting = <int, Completer<Object?>>{};
  final _over = Completer<void>();
  late final SendPort _worker;
  var _next = 0;

  /// Starts [serve] with [given] and answers what it says when it is ready.
  Future<Object?> begin<T>(
    String name,
    Future<void> Function((T, SendPort)) serve,
    T given,
  ) async {
    final ready = Completer<_Ready>();
    _told.listen((message) {
      switch (message) {
        case final _Ready says:
          ready.complete(says);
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
      serve,
      (given, _told.sendPort),
      debugName: name,
      onError: _told.sendPort,
      onExit: _told.sendPort,
    );
    final says = await ready.future;
    _worker = says.port;
    return says.given;
  }

  void _fail(String why) {
    for (final waits in _waiting.values) {
      waits.completeError(CoreFailure(why));
    }
    _waiting.clear();
  }

  Future<Object?> ask(String slot, List<Object?> args) {
    if (_over.isCompleted) {
      return Future.error(const CoreFailure('the library has stopped'));
    }
    final id = _next++;
    final answer = _waiting[id] = Completer<Object?>();
    _worker.send(_Call(id, slot, args));
    return answer.future;
  }

  /// Ends the isolate, once it has answered what it was asked.
  Future<void> close() async {
    if (!_over.isCompleted) {
      _worker.send(null);
      await _over.future;
    }
    _told.close();
  }
}

/// The library in the app's own native file, owned by one isolate of its own: every call blocks there, and the
/// window never waits for a server. A call there can take minutes (another machine asks its person), so what waits for
/// the person here is asked and answered from a second isolate over the same instance.
class NativeCore implements Core {
  NativeCore._();

  /// Opens the configuration file at [config], else the person's own. Browsers reach it at [link] (`pipe:NAME`,
  /// `unix:PATH`), else at the person's own place.
  /// With [browserProfile], a Chromium `--user-data-dir`, only its browser is told what to start.
  static Future<NativeCore> start({
    String? config,
    String? link,
    String? browserProfile,
  }) async {
    final core = NativeCore._();
    final settings = AppSettings(
      config: config,
      link: link,
      browserProfile: browserProfile,
    ).toDart();
    final app = await core._library.begin('library', _serve, settings);
    try {
      await core._person.begin('questions', _servePerson, app! as _Bound);
    } on Object {
      await core._library.close();
      rethrow;
    }
    return core;
  }

  final _library = _Lane();
  final _person = _Lane();

  /// The slots that answer at once and hold no lock another call can keep: safe beside one that runs.
  static const _quick = {
    'browsers',
    'answer_browser',
    'answer_browser_save',
    'sharing',
    'answer_request',
    'refuse_requests',
    'allow_program',
    'near',
    'pairing',
    'stop_pairing',
  };

  Future<Object?> _ask(String slot, [List<Object?> args = const []]) =>
      (_quick.contains(slot) ? _person : _library).ask(slot, args);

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
  Future<Routes> routes() async => Routes.fromDart(await _ask('routes'));

  @override
  Future<InstanceSaved> saveRoute(SavingRoute request) =>
      _saved('save_route', [request.toDart()]);

  @override
  Future<InstanceSaved> removeRoute(String name) =>
      _saved('remove_route', [name]);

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
  Future<Browsers> answerBrowserSave(int question, int choice) async =>
      Browsers.fromDart(await _ask('answer_browser_save', [question, choice]));

  @override
  Future<Browsers> forgetBrowser(String peer) async =>
      Browsers.fromDart(await _ask('forget_browser', [peer]));

  @override
  Future<BrowserSetup> browserSetup() async =>
      BrowserSetup.fromDart(await _ask('browser_setup'));

  @override
  Future<BrowserSetup> setUpBrowsers(bool on) async =>
      BrowserSetup.fromDart(await _ask('set_up_browsers', [on]));

  Future<InstanceSaved> _saved(String slot, [List<Object?> args = const []]) =>
      _ask(slot, args).then((plain) {
        final answer = w.Saved.fromDart(plain);
        return InstanceSaved(Outcome.of(answer.outcome.wire), why: answer.why);
      });

  @override
  Future<Sharing> sharing() async => Sharing.fromDart(await _ask('sharing'));

  @override
  Future<Sharing> answerRequest(int request, bool yes) async =>
      Sharing.fromDart(await _ask('answer_request', [request, yes]));

  @override
  Future<Sharing> refuseRequests(int request) async =>
      Sharing.fromDart(await _ask('refuse_requests', [request]));

  @override
  Future<Sharing> allowProgram(
    int request,
    MachineAccess access,
    bool ask,
  ) async => Sharing.fromDart(
    await _ask('allow_program', [request, access.wire, ask]),
  );

  @override
  Future<InstanceSaved> serveKeys(bool on) => _saved('serve_keys', [on]);

  @override
  Future<List<SshKeysKeysItem>> sshKeys() async =>
      SshKeys.fromDart(await _ask('ssh_keys')).keys;

  @override
  Future<InstanceSaved> saveSshKeys(List<SshKeysKeysItem> keys) =>
      _saved('save_ssh_keys', [SshKeys(keys: keys).toDart()]);

  @override
  Future<InstanceSaved> serveMachines(bool on, [String listen = '']) =>
      _saved('serve_machines', [on, listen]);

  @override
  Future<KnownMachines> machines() async {
    final answer = Machines.fromDart(await _ask('machines'));
    return KnownMachines(
      name: answer.name,
      id: answer.id,
      listen: answer.listen,
      announces: answer.announces ?? false,
      notAnnounced: answer.notAnnounced,
      machines: [
        for (final each in answer.machines) Machine.fromDart(each.toDart()),
      ],
      serving: Serving.fromDart(answer.serving?.toDart() ?? const {}),
    );
  }

  @override
  Future<InstanceSaved> announceMachines(bool on) =>
      _saved('announce_machines', [on]);

  @override
  Future<InstanceSaved> saveServing(Serving serving) =>
      _saved('save_serving', [serving.toDart()]);

  @override
  Future<List<WaysSameItem>> ways() async =>
      Ways.fromDart(await _ask('ways')).same;

  @override
  Future<Nearby> near(bool listen) async =>
      Nearby.fromDart(await _ask('near', [listen]));

  @override
  Future<InstanceSaved> saveMachine(Machine machine) =>
      _saved('save_machine', [machine.toDart()]);

  @override
  Future<InstanceSaved> removeMachine(String name) =>
      _saved('remove_machine', [name]);

  @override
  Future<InstanceSaved> servePrograms(bool on) =>
      _saved('serve_programs', [on]);

  @override
  Future<List<Program>> programs() async => [
    for (final each in Programs.fromDart(await _ask('programs')).programs)
      Program.fromDart(each.toDart()),
  ];

  @override
  Future<InstanceSaved> saveProgram(Program program) =>
      _saved('save_program', [program.toDart()]);

  @override
  Future<InstanceSaved> removeProgram(String name) =>
      _saved('remove_program', [name]);

  @override
  Future<Web> web() async => Web.fromDart(await _ask('web'));

  @override
  Future<InstanceSaved> serveWeb(Web web) =>
      _saved('serve_web', [web.toDart()]);

  @override
  Future<KeyMade> addKey(String name, MachineAccess access, bool ask) async =>
      KeyMade.fromDart(await _ask('add_key', [name, access.wire, ask]));

  @override
  Future<Pairing> pairMachine(PairingRequest request) async =>
      Pairing.fromDart(await _ask('pair_machine', [request.toDart()]));

  @override
  Future<Pairing> pairing() async => Pairing.fromDart(await _ask('pairing'));

  @override
  Future<Pairing> stopPairing() async =>
      Pairing.fromDart(await _ask('stop_pairing'));

  @override
  Future<Agents> agents() async => Agents.fromDart(await _ask('agents'));

  @override
  Future<InstanceSaved> saveAgents(Agents agents) =>
      _saved('save_agents', [agents.toDart()]);

  @override
  Future<InstanceSaved> addLibrary(String path) =>
      _saved('add_library', [path]);

  @override
  Future<InstanceSaved> removeLibrary(String path) =>
      _saved('remove_library', [path]);

  // The second isolate uses the instance the first one owns, so it ends before that is closed.
  @override
  Future<void> close() async {
    await _person.close();
    await _library.close();
  }
}

/// The app's provider bound to its kind, as another isolate of this process can use it: a call on it may be made from
/// any thread.
typedef _Bound = ({int table, int size, int ctx});

/// An isolate is ready to be asked at [port].
class _Ready {
  const _Ready(this.port, [this.given]);
  final SendPort port;
  final Object? given;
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
  await _answer(app, tell, (
    table: app.table.address,
    size: app.size,
    ctx: app.ctx.address,
  ));
  app.destroy();
  instance.close();
  registry.close();
}

/// The isolate for what waits for the person: the same instance, which the other one owns and closes.
Future<void> _servePerson((_Bound, SendPort) given) async {
  final (bound, tell) = given;
  final app = GuacaraApp.kind.remote(
    Pointer.fromAddress(bound.table),
    bound.size,
    Pointer.fromAddress(bound.ctx),
  );
  await _answer(app, tell);
}

/// Answers calls on [app] until it is told to end.
Future<void> _answer(
  GuacaraAppRemote app,
  SendPort tell, [
  _Bound? bound,
]) async {
  final asked = ReceivePort();
  tell.send(_Ready(asked.sendPort, bound));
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
      'routes' => app.routes(),
      'save_route' => app.saveRoute(a[0]),
      'remove_route' => app.removeRoute(a[0]! as String),
      'browsers' => app.browsers(),
      'serve_browsers' => app.serveBrowsers(a[0]! as bool),
      'answer_browser' => app.answerBrowser(a[0]! as int, a[1]! as bool),
      'answer_browser_save' => app.answerBrowserSave(
        a[0]! as int,
        a[1]! as int,
      ),
      'forget_browser' => app.forgetBrowser(a[0]! as String),
      'browser_setup' => app.browserSetup(),
      'set_up_browsers' => app.setUpBrowsers(a[0]! as bool),
      'sharing' => app.sharing(),
      'answer_request' => app.answerRequest(a[0]! as int, a[1]! as bool),
      'refuse_requests' => app.refuseRequests(a[0]! as int),
      'allow_program' => app.allowProgram(a[0]! as int, a[1], a[2]! as bool),
      'serve_programs' => app.servePrograms(a[0]! as bool),
      'programs' => app.programs(),
      'save_program' => app.saveProgram(a[0]),
      'remove_program' => app.removeProgram(a[0]! as String),
      'web' => app.web(),
      'serve_web' => app.serveWeb(a[0]),
      'add_key' => app.addKey(a[0]! as String, a[1], a[2]! as bool),
      'serve_keys' => app.serveKeys(a[0]! as bool),
      'ssh_keys' => app.sshKeys(),
      'save_ssh_keys' => app.saveSshKeys(a[0]),
      'serve_machines' => app.serveMachines(a[0]! as bool, a[1]! as String),
      'machines' => app.machines(),
      'announce_machines' => app.announceMachines(a[0]! as bool),
      'save_serving' => app.saveServing(a[0]),
      'ways' => app.ways(),
      'near' => app.near(a[0]! as bool),
      'save_machine' => app.saveMachine(a[0]),
      'remove_machine' => app.removeMachine(a[0]! as String),
      'pair_machine' => app.pairMachine(a[0]),
      'pairing' => app.pairing(),
      'stop_pairing' => app.stopPairing(),
      'agents' => app.agents(),
      'save_agents' => app.saveAgents(a[0]),
      'add_library' => app.addLibrary(a[0]! as String),
      'remove_library' => app.removeLibrary(a[0]! as String),
      _ => throw ArgumentError.value(slot, 'slot'),
    };
