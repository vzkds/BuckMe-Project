#!/bin/sh
# Number that grows with every commit. It starts above 100 because builds from before this
# repository are already installed, and Android refuses to go back to a lower number.
echo $((100 + $(git rev-list --count HEAD 2>/dev/null || echo 0)))
