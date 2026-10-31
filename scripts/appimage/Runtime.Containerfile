FROM docker.io/library/alpine:3.21@sha256:f765c92e59538d44c6946f8073bdbffd2e8d5916981161faed1b30aa0ef0c2c5
RUN apk add --no-cache bash alpine-sdk util-linux file autoconf automake libtool xz \
    eudev-dev gettext-dev linux-headers meson zstd-dev zstd-static zlib-dev \
    zlib-static clang musl-dev mimalloc-dev curl
COPY type2-runtime.tar.gz /sources/type2-runtime.tar.gz
RUN echo '21b78d2be9c81347880f0c8cb85cda890dc3d05c148e606f174acebb68aa364c  /sources/type2-runtime.tar.gz' | sha256sum -c - \
    && echo 'fedfad51acc2860b2916a1eef32ba4a500ff31ef' > /runtime-commit \
    && tar -C /sources -xf /sources/type2-runtime.tar.gz
WORKDIR /sources/type2-runtime-fedfad5
# 保留上游固定哈希校验；不删除临时目录，以便随包提供实际构建源码。
RUN sed -i '/trap cleanup EXIT/d; s/make -j"$(nproc)"/make -j4/; s/meson setup --prefix=\/usr/meson setup -Dutils=false -Dexamples=false -Dtests=false --prefix=\/usr/' scripts/common/install-dependencies.sh \
    && bash scripts/common/install-dependencies.sh \
    && cp /runtime-commit src/runtime/version \
    && bash scripts/build-runtime.sh \
    && apk info -v > /sources/alpine-packages.txt \
    && cp /tmp/tmp.*/fuse-3.15.0.tar.xz /sources/ \
    && cp /tmp/tmp.*/0.5.2.tar.gz /sources/squashfuse-0.5.2.tar.gz
