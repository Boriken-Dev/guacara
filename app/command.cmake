# Builds the `guacara` command with cargo and installs it as bin/guacara beside the app, whose own program has the same
# name. The app tells browsers and agents to start this one. For windows/ and linux/, after the install prefix is set.

if(FLUTTER_TARGET_PLATFORM STREQUAL "windows-x64")
  set(COMMAND_TRIPLE "x86_64-pc-windows-msvc")
elseif(FLUTTER_TARGET_PLATFORM STREQUAL "windows-arm64")
  set(COMMAND_TRIPLE "aarch64-pc-windows-msvc")
elseif(FLUTTER_TARGET_PLATFORM STREQUAL "linux-x64")
  set(COMMAND_TRIPLE "x86_64-unknown-linux-gnu")
elseif(FLUTTER_TARGET_PLATFORM STREQUAL "linux-arm64")
  set(COMMAND_TRIPLE "aarch64-unknown-linux-gnu")
else()
  message(FATAL_ERROR "no Rust target is known for ${FLUTTER_TARGET_PLATFORM}")
endif()

# A build started from a desktop often has no ~/.cargo/bin on its PATH.
find_program(CARGO cargo
  HINTS "$ENV{CARGO_HOME}/bin" "$ENV{USERPROFILE}/.cargo/bin" "$ENV{HOME}/.cargo/bin")
if(NOT CARGO)
  message(FATAL_ERROR "cargo was not found: install Rust with rustup (https://rustup.rs)")
endif()

get_filename_component(WORKSPACE "${CMAKE_CURRENT_LIST_DIR}/.." ABSOLUTE)
set(COMMAND_PROFILE "$<IF:$<CONFIG:Debug>,dev,release>")
set(COMMAND_FOLDER "$<IF:$<CONFIG:Debug>,debug,release>")

# Always asked: cargo knows whether anything changed.
add_custom_target(guacara_command ALL
  COMMAND "${CARGO}" build --locked --package guacara-cli --bin guacara
    --profile "${COMMAND_PROFILE}" --target "${COMMAND_TRIPLE}"
    --manifest-path "${WORKSPACE}/Cargo.toml" --target-dir "${WORKSPACE}/target"
  WORKING_DIRECTORY "${WORKSPACE}"
  COMMENT "Building the guacara command"
  VERBATIM)

install(PROGRAMS
  "${WORKSPACE}/target/${COMMAND_TRIPLE}/${COMMAND_FOLDER}/guacara${CMAKE_EXECUTABLE_SUFFIX}"
  DESTINATION "${CMAKE_INSTALL_PREFIX}/bin"
  COMPONENT Runtime)
