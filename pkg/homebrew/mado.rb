# frozen_string_literal: true

class Mado < Formula
  desc "Fast Markdown linter written in Rust"
  homepage "https://github.com/akiomik/mado"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/akiomik/mado/releases/download/v0.5.1/mado-macOS-arm64.tar.gz"
      sha256 "dfd76a5fca45abea680b84f183d1a2da1f193f263d2c57714a36927c0891588a"
    end

    on_intel do
      url "https://github.com/akiomik/mado/releases/download/v0.5.1/mado-macOS-x86_64.tar.gz"
      sha256 "b37e1d7b375d8aa6c5bedba4e4c05819b9e59a2bb83fa7e2f0525be0ca13714f"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/akiomik/mado/releases/download/v0.5.1/mado-Linux-gnu-arm64.tar.gz"
      sha256 "f0ce607ba42d9403abfc5f6ebe008829d7503989b948512ceec0a05df5108576"
    end

    on_intel do
      url "https://github.com/akiomik/mado/releases/download/v0.5.1/mado-Linux-gnu-x86_64.tar.gz"
      sha256 "3fa358fa5584d181da305160dfc1edea9ae7c6cb3dc2a70613f5e24746e9bc68"
    end
  end

  def install
    bin.install "mado"
  end

  test do
    assert_equal "mado #{version}", shell_output("#{bin}/mado --version").strip
  end
end
