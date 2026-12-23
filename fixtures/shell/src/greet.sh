# Greets people. Meant to be sourced.

greet() {
  if [ -z "${1-}" ]; then
    echo "greet: a name is needed" >&2
    return 2
  fi
  echo "Hello, $1!"
}
