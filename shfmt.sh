#!/bin/sh

cd "$(dirname "$0")" || exit 1

# Options for shfmt:
# -i 4:  indent with 4 spaces
# -sr:   space after redirect operators
# -kp:   keep column alignment for & and &&
# -w:    write changes back to the file

echo "Formatting shell scripts..."

find . -type f -name "*.sh" \
    ! -path './carch-core/src/modules/Browser/Extensions.sh' \
    ! -path './carch-core/src/modules/Desktop/Dwm.sh' \
    ! -path './carch-core/src/modules/Packages/Streaming.sh' \
    -print0 | xargs -0 shfmt -i 4 -sr -kp -w

echo "Formatting complete."
