# frozen_string_literal: true

class Mado < Formula
  desc "Fast Markdown linter written in Rust"
  homepage "https://github.com/akiomik/mado"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/akiomik/mado/releases/download/v0.5.0/mado-macOS-arm64.tar.gz"
      sha256 "1a7f59b9e0803150c1448f217c5cbd9e14c394a74f2a34482693dc89d00608de"
    end

    on_intel do
      url "https://github.com/akiomik/mado/releases/download/v0.5.0/mado-macOS-x86_64.tar.gz"
      sha256 "918c9c55f1b809f59844ad397493f3350267d3678d0760f8cd3d8d86b716183d"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/akiomik/mado/releases/download/v0.5.0/mado-Linux-gnu-arm64.tar.gz"
      sha256 "5727105de7a9f9ea87caa86f4a05a9ee9a8ff74887758f9898b823e65dbc83f5"
    end

    on_intel do
      url "https://github.com/akiomik/mado/releases/download/v0.5.0/mado-Linux-gnu-x86_64.tar.gz"
      sha256 "596f1b0991cf825a76ea542481f02769b24260eb9c3e72a600903ae76cf15d47"
    end
  end

  def install
    bin.install "mado"
  end

  test do
    assert_equal "mado #{version}", shell_output("#{bin}/mado --version").strip
  end
end
