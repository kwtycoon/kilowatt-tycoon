"""Compare the unpacked game and host to the verified archives without extracting."""

from pathlib import Path, PurePosixPath
import sys
import tarfile


def compare(archive, directory, prefix=""):
    files = {}
    for path in directory.rglob("*"):
        if path.is_symlink() or not (path.is_dir() or path.is_file()):
            raise ValueError(f"Unexpected release entry: {path}")
        if path.is_file():
            files[PurePosixPath(prefix, path.relative_to(directory))] = path
    count = len(files)
    if not count:
        raise ValueError(f"Empty release directory: {directory}")

    # Look up names in the known directory inventory. Never open a filesystem
    # path supplied by the archive. Pop each file once to reject duplicates.
    with tarfile.open(archive, "r|gz") as bundle:
        for member in bundle:
            if member.isdir():
                continue
            path = files.pop(PurePosixPath(member.name), None)
            if not member.isfile() or path is None:
                raise ValueError(f"Unexpected or duplicate file in {archive.name}: {member.name}")
            with bundle.extractfile(member) as packed, path.open("rb") as staged:
                while chunk := packed.read(256 * 1024):
                    if staged.read(len(chunk)) != chunk:
                        raise ValueError(f"{path} differs from {archive.name}")
                if staged.read(1):
                    raise ValueError(f"{path} differs from {archive.name}")
    if files:
        raise ValueError(f"Missing from {archive.name}: {min(files)}")
    return count


if __name__ == "__main__":
    root = Path(sys.argv[1])
    for name, prefix in (("kwt-host", "kwt-host"), ("kwt-game-web", "")):
        try:
            total = compare(root / f"{name}.tar.gz", root / name, prefix)
        except (ValueError, OSError, tarfile.TarError, EOFError) as error:
            sys.exit(str(error))
        print(f"Verified all {total} files in {name}.tar.gz")
