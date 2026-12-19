# Só embala um `saga-central` de Linux já compilado, posto nesta pasta. Nada se compila aqui dentro: a
# VPS tem um núcleo e 4 GB, e uma compilação a derrubaria com a call de todos junto.
#
# O Debian, e não uma imagem vazia, porque aceita o binário ligado à glibc e o estático.
FROM debian:13-slim
COPY --chmod=755 saga-central /usr/local/bin/saga-central
WORKDIR /srv
CMD ["saga-central"]
