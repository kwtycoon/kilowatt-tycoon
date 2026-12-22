#!/bin/sh
# Exercise the public artifacts, including resolution outside the SDK reactor.
set -eu
cd "$(dirname "$0")"
if [ -n "${JAVA_HOME:-}" ]; then
  export PATH="$JAVA_HOME/bin:$PATH"
fi
# Regenerate the API and recompile the consumer even for a reused SNAPSHOT.
# These clean goals affect only the Maven targets, leaving Cargo's cache intact.
./mvnw -B -ntp clean install "$@"
./mvnw -B -ntp -f example/pom.xml clean package

# No Maven transitive dependencies may leak into a controller-only build.
contract=$(find contract/target -maxdepth 1 -name 'kwt-contract-*.jar' \
  ! -name '*-sources.jar' ! -name '*-javadoc.jar')
test "$(jdeps --print-module-deps "$contract")" = java.base
javac --release 17 -cp "$contract" -d example/target/contract-only \
  example/src/main/java/example/Controller.java
java -jar example/target/station.jar
java -cp example/target/station.jar example.Repair
