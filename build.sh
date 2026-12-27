#!/bin/sh
# 맥에서 한 번 실행한다: sh build.sh (Xcode 명령줄 도구가 필요하다)
cd "$(dirname "$0")" && swiftc -O -swift-version 5 gesture.swift -o gesture
